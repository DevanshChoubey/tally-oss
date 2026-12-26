//! Whole-number arithmetic for the page: lengths in millionths of a point, no floats.

use ledgerly_core::Decimal;
use lopdf::Object;

/// One, in the units used here.
pub(super) const ONE: i64 = 1_000_000;
/// The largest number kept: about ten million points, far past any page.
const MOST: i64 = 10_000_000 * ONE;

/// A PDF number in millionths, held inside [`MOST`]. `None` when the object is no number.
pub(super) fn number(object: &Object) -> Option<i64> {
    let held = |v: i64| v.clamp(-MOST, MOST);
    if let Object::Integer(i) = object {
        return Some(held(i.saturating_mul(ONE)));
    }
    let Object::Real(r) = object else {
        return None;
    };
    let value = Decimal::try_from(*r).ok()?;
    let scaled = value.checked_mul(Decimal::from(ONE))?;
    i64::try_from(scaled.trunc()).ok().map(held)
}

/// The product of two numbers in millionths.
pub(super) fn times(a: i64, b: i64) -> i64 {
    let product = i128::from(a) * i128::from(b) / i128::from(ONE);
    i64::try_from(product).map_or(if product < 0 { -MOST } else { MOST }, |v| {
        v.clamp(-MOST, MOST)
    })
}

/// A transformation `[a b c d e f]` (ISO 32000-1, 8.3.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Matrix {
    pub a: i64,
    pub b: i64,
    pub c: i64,
    pub d: i64,
    pub e: i64,
    pub f: i64,
}

impl Matrix {
    pub(super) const IDENTITY: Matrix = Matrix {
        a: ONE,
        b: 0,
        c: 0,
        d: ONE,
        e: 0,
        f: 0,
    };

    pub(super) fn moved(e: i64, f: i64) -> Matrix {
        Matrix {
            e,
            f,
            ..Matrix::IDENTITY
        }
    }

    pub(super) fn read(numbers: &[Object]) -> Option<Matrix> {
        let numbers: Vec<i64> = numbers.iter().map(number).collect::<Option<_>>()?;
        if numbers.len() != 6 {
            return None;
        }
        let mut next = numbers.into_iter();
        Some(Matrix {
            a: next.next()?,
            b: next.next()?,
            c: next.next()?,
            d: next.next()?,
            e: next.next()?,
            f: next.next()?,
        })
    }

    /// This transformation, then `next`.
    pub(super) fn then(self, next: Matrix) -> Matrix {
        let sum = |x: i64, y: i64| x.saturating_add(y).clamp(-MOST, MOST);
        Matrix {
            a: sum(times(self.a, next.a), times(self.b, next.c)),
            b: sum(times(self.a, next.b), times(self.b, next.d)),
            c: sum(times(self.c, next.a), times(self.d, next.c)),
            d: sum(times(self.c, next.b), times(self.d, next.d)),
            e: sum(sum(times(self.e, next.a), times(self.f, next.c)), next.e),
            f: sum(sum(times(self.e, next.b), times(self.f, next.d)), next.f),
        }
    }

    pub(super) fn apply(self, x: i64, y: i64) -> (i64, i64) {
        let sum = |p: i64, q: i64, r: i64| p.saturating_add(q).saturating_add(r).clamp(-MOST, MOST);
        (
            sum(times(x, self.a), times(y, self.c), self.e),
            sum(times(x, self.b), times(y, self.d), self.f),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_products_are_exact_to_a_millionth() {
        assert_eq!(number(&Object::Real(0.5)), Some(500_000));
        assert_eq!(number(&Object::Integer(-3)), Some(-3 * ONE));
        // 0.5 x 12 = 6.
        assert_eq!(times(500_000, 12 * ONE), 6 * ONE);
        // Scaled by 2 then moved by (10, 20): (3, 4) goes to (16, 28).
        let m = Matrix {
            a: 2 * ONE,
            d: 2 * ONE,
            ..Matrix::IDENTITY
        }
        .then(Matrix::moved(10 * ONE, 20 * ONE));
        assert_eq!(m.apply(3 * ONE, 4 * ONE), (16 * ONE, 28 * ONE));
    }

    #[test]
    fn a_number_past_any_page_is_held() {
        assert_eq!(number(&Object::Integer(i64::MAX)), Some(MOST));
        assert_eq!(times(MOST, MOST), MOST);
        assert_eq!(number(&Object::Real(f64::NAN)), None);
    }
}
