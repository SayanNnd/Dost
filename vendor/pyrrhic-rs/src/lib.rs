//! The chess engine can read large files with solved endgames through the library pyrrhic-rs. Dost has no such files, and that library does not
//! compile for ARM phones. This has the same names and always says that there are no files, so the engine thinks for itself.
use std::marker::PhantomData;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Color {
    Black,
    White,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Piece {
    Pawn,
    Knight,
    Bishop,
    Rook,
    Queen,
    King,
}

pub trait EngineAdapter: Clone {
    fn pawn_attacks(color: Color, square: u64) -> u64;
    fn knight_attacks(square: u64) -> u64;
    fn bishop_attacks(square: u64, occupied: u64) -> u64;
    fn rook_attacks(square: u64, occupied: u64) -> u64;
    fn queen_attacks(square: u64, occupied: u64) -> u64;
    fn king_attacks(square: u64) -> u64;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WdlProbeResult {
    Loss,
    BlessedLoss,
    Draw,
    CursedWin,
    Win,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DtzResult {
    pub wdl: WdlProbeResult,
    pub from_square: u8,
    pub to_square: u8,
    pub promotion: Piece,
    pub ep: bool,
    pub dtz: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DtzProbeValue {
    Failed,
    DtzResult(DtzResult),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DtzProbeResult {
    pub root: DtzProbeValue,
}

/// There are never any files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoFiles;

/// Nobody can make one, because `new` always fails.
#[derive(Clone)]
pub struct TableBases<E: EngineAdapter>(PhantomData<E>);

#[allow(clippy::too_many_arguments)]
impl<E: EngineAdapter> TableBases<E> {
    pub fn new<P: AsRef<str>>(_: P) -> Result<Self, NoFiles> {
        Err(NoFiles)
    }

    pub fn probe_wdl(&self, _: u64, _: u64, _: u64, _: u64, _: u64, _: u64, _: u64, _: u64, _: u32, _: bool) -> Result<WdlProbeResult, NoFiles> {
        Err(NoFiles)
    }

    pub fn probe_root(&self, _: u64, _: u64, _: u64, _: u64, _: u64, _: u64, _: u64, _: u64, _: u32, _: u32, _: bool) -> Result<DtzProbeResult, NoFiles> {
        Err(NoFiles)
    }

    pub fn max_pieces(&self) -> u32 {
        0
    }
}
