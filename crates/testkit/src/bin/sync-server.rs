//! `sync-server [address] [file]`: the small server for a test with two devices. The words of the user stay closed on it.
//! For another device in the home network: `sync-server 0.0.0.0:5200 sync.json`, and the address of this computer in the settings of Dost.
use dost_testkit::sync::Server;

#[tokio::main(flavor = "current_thread")]
async fn main() -> std::io::Result<()> {
    let mut args = std::env::args().skip(1);
    let address = args.next().unwrap_or_else(|| "127.0.0.1:5200".into());
    let server = Server::open(&address, args.next().map(Into::into)).await?;
    println!("Dost sync server: {}", server.url);
    std::future::pending().await
}
