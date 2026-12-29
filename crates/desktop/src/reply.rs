//! The trained reader of a yes or a no: MuRIL, on this computer and with no request. It is a second opinion next to Prism.
//! The model is a file of 250 MB that does not come with Dost: `fetch` gets it once. Without it Prism reads the reply alone.
//! How we trained it: training/README.md on the training branch. training/pack.py makes the file.
use std::{fmt::Write, fs::File, path::Path, time::Duration};

use candle_core::{
    D, Device, Error, Module, Result, Tensor,
    quantized::{QMatMul, QTensor, gguf_file::Content},
};
use candle_nn::{LayerNorm, ops::softmax_last_dim};
use dost_core::agent::safety::Answer;
use sha2::{Digest, Sha256};
use tokenizers::{Tokenizer, TruncationParams, TruncationStrategy};
use tokio::io::AsyncWriteExt;

pub const FILE: &str = "reply-reader.gguf";
/// Where everybody can get the file.
pub const ADDRESS: &str = "https://github.com/SayanNnd/Dost/releases/download/v0.4/reply-reader.gguf";
/// The SHA-256 of the file. Other bytes never become the model.
pub const MARK: &str = "d08530cdbcfa74d73c098eb53d22c29a603a5d030b6b51e03a44ac3cf274d503";
/// A yes below this is unclear. It comes from replies that the model did not train on: training/report.py.
const YES_ABOVE: f32 = 0.3;
const HEADS: usize = 12;
const LAYERS: usize = 12;
const WIDTH: usize = 768;
/// 32 numbers in the file: a scale of two bytes, then one byte for each number.
const BLOCK: usize = 34;

/// The threads of candle wait in a busy loop, one for each core. When something else uses a core, all wait, and a reply takes seconds. One thread
/// needs less than 0.1 seconds on every computer that we measured. Call it first in `main`, before there is a second thread.
pub fn use_one_thread() {
    // SAFETY: no other thread reads or writes the environment yet.
    unsafe { std::env::set_var("RAYON_NUM_THREADS", "1") };
}

/// Gets the file into `folder` and says how much of it is there, in percent. The bytes get the name of the model only when all of them are right.
pub async fn fetch(address: &str, mark: &str, folder: &Path, tell: impl Fn(u8)) -> dost_core::Result<()> {
    let part = folder.join("reply-reader.part");
    let got = load(address, mark, &part, tell).await;
    let done = match got {
        Ok(()) => tokio::fs::rename(&part, folder.join(FILE)).await.map_err(problem),
        error => error,
    };
    if done.is_err() {
        let _ = tokio::fs::remove_file(&part).await;
    }
    done
}

fn problem(_: impl std::error::Error) -> dost_core::Error {
    dost_core::Error::new("Dost could not get the file of the model.")
}

async fn load(address: &str, mark: &str, part: &Path, tell: impl Fn(u8)) -> dost_core::Result<()> {
    let client = reqwest::Client::builder().connect_timeout(Duration::from_secs(10)).read_timeout(Duration::from_secs(60)).build().map_err(problem)?;
    let mut response = client.get(address).send().await.and_then(reqwest::Response::error_for_status).map_err(problem)?;
    let size = response.content_length().unwrap_or_default().max(1);
    let mut file = tokio::fs::File::create(part).await.map_err(problem)?;
    let (mut sum, mut have) = (Sha256::new(), 0);
    while let Some(bytes) = response.chunk().await.map_err(problem)? {
        sum.update(&bytes);
        file.write_all(&bytes).await.map_err(problem)?;
        have += bytes.len() as u64;
        tell((have * 100 / size).min(100) as u8);
    }
    file.sync_all().await.map_err(problem)?;
    let sum = sum.finalize().iter().fold(String::new(), |mut all, byte| {
        let _ = write!(all, "{byte:02x}");
        all
    });
    if sum == mark { Ok(()) } else { Err(dost_core::Error::new("The file of the model is damaged.")) }
}

/// Windows says that the user pays for each byte, as with the hotspot of a phone.
#[cfg(windows)]
pub fn metered() -> bool {
    use windows::Networking::Connectivity::{NetworkCostType, NetworkInformation};
    let line = NetworkInformation::GetInternetConnectionProfile().and_then(|line| line.GetConnectionCost()).and_then(|cost| cost.NetworkCostType());
    line.is_ok_and(|kind| kind == NetworkCostType::Fixed || kind == NetworkCostType::Variable)
}

#[cfg(not(windows))]
pub fn metered() -> bool {
    false
}

struct Linear(QMatMul, Tensor);

impl Module for Linear {
    fn forward(&self, x: &Tensor) -> Result<Tensor> {
        self.0.forward(x)?.broadcast_add(&self.1)
    }
}

struct Layer {
    query: Linear,
    key: Linear,
    value: Linear,
    joined: Linear,
    joined_norm: LayerNorm,
    wide: Linear,
    narrow: Linear,
    narrow_norm: LayerNorm,
}

impl Layer {
    fn forward(&self, x: &Tensor) -> Result<Tensor> {
        let words = x.dim(0)?;
        let heads = |t: Tensor| t.reshape((words, HEADS, WIDTH / HEADS))?.transpose(0, 1)?.contiguous();
        let (q, k, v) = (heads(self.query.forward(x)?)?, heads(self.key.forward(x)?)?, heads(self.value.forward(x)?)?);
        let weights = softmax_last_dim(&(q.matmul(&k.transpose(1, 2)?.contiguous()?)? / ((WIDTH / HEADS) as f64).sqrt())?)?;
        let seen = weights.matmul(&v)?.transpose(0, 1)?.contiguous()?.reshape((words, WIDTH))?;
        let x = self.joined_norm.forward(&(x + self.joined.forward(&seen)?)?)?;
        let more = self.narrow.forward(&self.wide.forward(&x)?.gelu_erf()?)?;
        self.narrow_norm.forward(&(x + more)?)
    }
}

pub struct ReplyReader {
    tokenizer: Tokenizer,
    /// The table of words stays small in memory: only the rows of a reply become large numbers.
    words: QTensor,
    places: Tensor,
    parts: Tensor,
    norm: LayerNorm,
    layers: Vec<Layer>,
    pooler: Linear,
    last: Linear,
}

impl ReplyReader {
    pub fn open(file: &Path) -> Result<Self> {
        let mut file = std::io::BufReader::new(File::open(file)?);
        let content = Content::read(&mut file)?;
        let mut tensor = |name: &str| content.tensor(&mut file, name, &Device::Cpu);
        let mut plain = |name: &str| tensor(name)?.dequantize(&Device::Cpu);
        let places = plain("bert.embeddings.position_embeddings.weight")?;
        let parts = plain("bert.embeddings.token_type_embeddings.weight")?;
        let mut norm =
            |name: &str| Ok::<_, Error>(LayerNorm::new(plain(&format!("{name}.LayerNorm.weight"))?, plain(&format!("{name}.LayerNorm.bias"))?, 1e-12));
        let first = norm("bert.embeddings")?;
        let mut norms = Vec::new();
        for n in 0..LAYERS {
            norms.push((norm(&format!("bert.encoder.layer.{n}.attention.output"))?, norm(&format!("bert.encoder.layer.{n}.output"))?));
        }
        let mut linear = |name: &str| {
            let bias = tensor(&format!("{name}.bias"))?.dequantize(&Device::Cpu)?;
            Ok::<_, Error>(Linear(QMatMul::from_qtensor(tensor(&format!("{name}.weight"))?)?, bias))
        };
        let mut layers = Vec::new();
        for (n, (joined_norm, narrow_norm)) in norms.into_iter().enumerate() {
            let mut part = |name: &str| linear(&format!("bert.encoder.layer.{n}.{name}"));
            layers.push(Layer {
                query: part("attention.self.query")?,
                key: part("attention.self.key")?,
                value: part("attention.self.value")?,
                joined: part("attention.output.dense")?,
                joined_norm,
                wide: part("intermediate.dense")?,
                narrow: part("output.dense")?,
                narrow_norm,
            });
        }
        let (pooler, last) = (linear("bert.pooler.dense")?, linear("classifier")?);
        let words = tensor("bert.embeddings.word_embeddings.weight")?;
        let mut tokenizer: Tokenizer =
            content.metadata.get("tokenizer.json").ok_or_else(|| Error::msg("the file has no tokenizer"))?.to_string()?.parse().map_err(Error::wrap)?;
        // As in the training: a long question loses its end, and the reply never does.
        let cut = TruncationParams { max_length: 96, strategy: TruncationStrategy::OnlySecond, ..Default::default() };
        tokenizer.with_truncation(Some(cut)).map_err(Error::wrap)?;
        Ok(Self { tokenizer, words, places, parts, norm: first, layers, pooler, last })
    }

    fn rows(&self, ids: &[u32]) -> Result<Tensor> {
        let table = self.words.data()?;
        let size = WIDTH / 32 * BLOCK;
        let mut rows = Vec::with_capacity(ids.len() * WIDTH);
        for &id in ids {
            let at = id as usize * size;
            for block in table.get(at..at + size).ok_or_else(|| Error::msg("a word outside the table"))?.as_chunks::<BLOCK>().0 {
                let scale = half::f16::from_le_bytes([block[0], block[1]]).to_f32();
                rows.extend(block[2..].iter().map(|&n| f32::from(n.cast_signed()) * scale));
            }
        }
        Tensor::from_vec(rows, (ids.len(), WIDTH), &Device::Cpu)
    }

    /// The shares of yes, no, change and unclear.
    pub fn shares(&self, question: &str, reply: &str) -> Result<Vec<f32>> {
        let text = self.tokenizer.encode((reply, question), true).map_err(Error::wrap)?;
        let parts = Tensor::new(text.get_type_ids(), &Device::Cpu)?;
        let mut x = ((self.rows(text.get_ids())? + self.places.narrow(0, 0, text.len())?)? + self.parts.index_select(&parts, 0)?)?;
        x = self.norm.forward(&x)?;
        for layer in &self.layers {
            x = layer.forward(&x)?;
        }
        let whole = self.pooler.forward(&x.narrow(0, 0, 1)?)?.tanh()?;
        softmax_last_dim(&self.last.forward(&whole)?)?.squeeze(D::Minus2)?.to_vec1()
    }

    pub fn read(&self, question: &str, reply: &str) -> Result<Answer> {
        let shares = self.shares(question, reply)?;
        let best = (0..4).max_by(|&a, &b| shares[a].total_cmp(&shares[b])).unwrap_or(3);
        Ok(match best {
            0 if shares[0] >= YES_ABOVE => Answer::Yes,
            1 => Answer::No,
            2 => Answer::Change,
            _ => Answer::Unclear,
        })
    }
}
