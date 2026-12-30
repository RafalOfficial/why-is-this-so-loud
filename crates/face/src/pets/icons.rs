//! The faces for icons. One drawing for each size Windows asks for, because nothing that small survives being made smaller.
use super::{Who, dots::*};
use kit::Sprite;
use std::sync::LazyLock;

static BOOK: LazyLock<Book> = LazyLock::new(|| Book::read(include_str!("icons.txt")));

/// Which drawing fills `size` pixels best in whole dots, and how big its dots are. When two do it nearly as well, it's the one with
/// more in it.
pub fn fit(who: Who, size: i32) -> (i32, i32) {
    let all: &[i32] = if who == Who::Fox { &[16, 20, 24, 32, 40, 48, 64] } else { &[16, 20, 24] };
    let fills = |n: &i32| (size / n * n) as f32 / size as f32;
    let best = all.iter().map(fills).fold(0.0, f32::max);
    let n = all.iter().rev().find(|n| fills(n) > best - 0.1).copied().unwrap_or(16);
    (n, (size / n).max(1))
}

/// The drawing for `size` dots. `shut` = its eyes are shut.
pub fn face(who: Who, glasses: bool, size: i32, shut: bool) -> Sprite {
    if who == Who::Fox && size == 32 {
        return super::fox::small_face(shut);
    }
    let name = match (who, size) {
        (Who::Fox, 20) => "fox.20",
        (Who::Fox, 24) => "fox.24",
        (Who::Fox, 40) => "fox.40",
        (Who::Fox, 48) => "fox.48",
        (Who::Fox, 64) => "fox.64",
        (Who::Fox, _) => "fox.16",
        (Who::Pigeon, 20) => "pigeon.20",
        (Who::Pigeon, 24) => "pigeon.24",
        (Who::Pigeon, _) => "pigeon.16",
    };
    // Behind sunglasses nobody sees whether they are shut.
    let which = if who == Who::Pigeon && glasses { 2 } else { shut as usize };
    let mut b = Board::new();
    b.put(BOOK.one(false, name, which), 0, 0);
    b.done().pic
}
