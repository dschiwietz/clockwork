use chess_core::types::board::board::Board;
use chess_core::types::color::Color;
use chess_core::types::moves::Move;
use chess_core::types::piece::Piece;
use chess_core::types::square::Square;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::search::config::SearchParams;
use crate::search::score::Score;

const BUCKET_SIZE: usize = 4;

#[derive(Debug, Clone)]
pub struct ZobristKeys {
    pub piece_keys: [[u64; 64]; Piece::COUNT],
    pub black_to_move_key: u64,
    pub castling_keys: [u64; 4],
    pub en_passant_keys: [u64; 8],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableEntryFlag {
    None,
    All,
    Cut,
    Pv,
}

impl Default for TableEntryFlag {
    fn default() -> Self {
        TableEntryFlag::All
    }
}

#[derive(Debug, Clone, Copy)]
pub struct TTEntry {
    pub hash: u64,
    pub best_move: Move,
    pub score: Score,
    pub depth: u8,
    pub flag: TableEntryFlag,
    pub age: u8,
}

impl TTEntry {
    #[inline(always)]
    pub fn empty() -> Self {
        Self {
            hash: 0,
            best_move: Move::NONE,
            score: Score::INVALID,
            depth: 0,
            flag: TableEntryFlag::None,
            age: 0,
        }
    }

    #[inline(always)]
    pub fn get_score(&self, params: &SearchParams) -> Option<Score> {
        if self.depth < params.depth as u8 {
            return None;
        }

        match self.flag {
            TableEntryFlag::Pv => Some(self.score),
            TableEntryFlag::Cut if self.score >= params.beta => Some(params.beta),
            TableEntryFlag::All if self.score <= params.alpha => Some(params.alpha),
            _ => None,
        }
    }

    #[inline(always)]
    pub fn adjust_mate_score(&mut self, ply: i16) {
        if self.score.is_mating() {
            self.score += ply;
        } else if self.score.is_getting_mated() {
            self.score -= ply;
        }
    }
}

#[repr(align(16))]
pub struct AtomicTTEntry {
    pub hash: AtomicU64,
    pub data: AtomicU64,
}

impl AtomicTTEntry {
    pub fn empty() -> Self {
        Self {
            hash: AtomicU64::new(0),
            data: AtomicU64::new(0),
        }
    }

    #[inline(always)]
    pub fn save(&self, entry: &TTEntry) {
        let packed = self.pack_data(entry);
        self.data.store(packed, Ordering::Relaxed);
        self.hash.store(entry.hash^packed, Ordering::Relaxed);
    }

    #[inline(always)]
    pub fn clear(&self) {
        self.data.store(0, Ordering::Relaxed);
        self.hash.store(0, Ordering::Relaxed);
    }

    #[inline(always)]
    pub fn get(&self) -> TTEntry {
        let data = self.data.load(Ordering::Relaxed);
        let hash = self.hash.load(Ordering::Relaxed)^data;
        self.unpack_data(hash, data)
    }

    #[inline(always)]
    fn pack_data(&self, entry: &TTEntry) -> u64 {
        let mut data = 0u64;
        data |= entry.best_move.0 as u64;
        data |= (entry.score.0 as u16 as u64) << 16;
        data |= (entry.depth as u64) << 32;
        data |= (entry.flag as u8 as u64) << 48;
        data |= (entry.age as u8 as u64) << 56;
        data
    }

    #[inline(always)]
    fn unpack_data(&self, hash: u64, data: u64) -> TTEntry {
        TTEntry {
            hash,
            best_move: Move((data & 0xFFFF) as u16),
            score: Score(((data >> 16) & 0xFFFF) as i16),
            depth: ((data >> 32) & 0xFF) as u8,
            flag: unsafe { std::mem::transmute(((data >> 48) & 0xFF) as u8) },
            age: ((data >> 56) & 0xFF) as u8,
        }
    }
}

#[repr(align(64))]
pub struct TTBucket {
    pub entries: [AtomicTTEntry; BUCKET_SIZE],
}

impl TTBucket {
    pub fn empty() -> Self {
        Self {
            entries: std::array::from_fn(|_| AtomicTTEntry::empty()),
        }
    }
}

pub struct TranspositionTable {
    pub table: Vec<TTBucket>,
    pub mask: usize,
}

impl TranspositionTable {
    pub fn new(total_mb: usize) -> Self {
        let bucket_size = std::mem::size_of::<TTBucket>();
        let mut num_buckets = (total_mb * 1024 * 1024) / bucket_size;

        num_buckets = if num_buckets == 0 {
            0
        } else {
            1 << num_buckets.ilog2()
        };

        let mut table = Vec::with_capacity(num_buckets);
        for _ in 0..num_buckets {
            table.push(TTBucket::empty());
        }

        Self {
            table,
            mask: num_buckets.saturating_sub(1),
        }
    }

    #[inline(always)]
    fn get_index(&self, hash: u64) -> usize {
        (hash as usize) & self.mask
    }

    #[inline(always)]
    pub fn store(
        &self,
        hash: u64,
        best_move: Move,
        mut score: Score,
        depth: u8,
        flag: TableEntryFlag,
        _ply: usize,
        age: u8,
    ) {
        if self.table.is_empty()
            || best_move == Move::NONE
            || score == Score::INVALID
            || score == -Score::INVALID
        {
            return;
        }

        if score.is_mating(){
            score.0+=_ply as i16;
        }
        if score.is_getting_mated(){
            score.0-=_ply as i16;
        }

        let index = self.get_index(hash);
        let bucket = unsafe { self.table.get_unchecked(index) };

        let mut replace_idx = 0usize;
        let mut worst_value = i32::MAX;

        for (i, slot) in bucket.entries.iter().enumerate() {
            let entry = slot.get();

            // Exact hash → overwrite
            if entry.hash == hash {
                slot.save(&TTEntry {
                    hash,
                    best_move,
                    score,
                    depth,
                    flag,
                    age,
                });
                return;
            }

            // Empty slot → use immediately
            if entry.flag == TableEntryFlag::None {
                slot.save(&TTEntry {
                    hash,
                    best_move,
                    score,
                    depth,
                    flag,
                    age,
                });
                return;
            }

            // Replacement heuristic: prefer replacing shallow & old entries
            let age_diff = age.wrapping_sub(entry.age) as i32;
            let value = entry.depth as i32 - 8 * age_diff;
            if value < worst_value {
                worst_value = value;
                replace_idx = i;
            }
        }

        bucket.entries[replace_idx].save(&TTEntry {
            hash,
            best_move,
            score,
            depth,
            flag,
            age,
        });
    }

    #[inline(always)]
    pub fn probe(&self, zobrist_hash: u64, _ply: usize) -> Option<TTEntry> {
        if self.table.is_empty() {
            return None;
        }

        let index = self.get_index(zobrist_hash);
        let bucket = unsafe { self.table.get_unchecked(index) };

        for slot in bucket.entries.iter() {
            let mut entry = slot.get();
            if entry.hash == zobrist_hash && entry.flag != TableEntryFlag::None {
                if entry.score.is_mating(){
                    entry.score.0-=_ply as i16;
                }
                if entry.score.is_getting_mated(){
                    entry.score.0+=_ply as i16;
                }
                return Some(entry);
            }
        }

        None
    }

    pub fn clear(&self) {
        for bucket in &self.table {
            for entry in &bucket.entries {
                entry.clear();
            }
        }
    }
}
