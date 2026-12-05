//! The "Sales by month, before GST" bars. The engine gives each month's total
//! ([`ledgerly_api::MonthSales`]); this file only turns them into bar heights and words. A
//! height is a share of the tallest bar, used for drawing; no figure is derived (rule C4).

use ledgerly_api::MonthSales;
use ledgerly_core::Paise;

use crate::i18n::Tr;
use crate::ui::format;

/// One bar of the chart.
#[derive(Debug, Clone, PartialEq)]
pub struct Bar {
    /// The month's three-letter name, drawn under the bar.
    pub label: String,
    /// The engine's total for the month.
    pub value: Paise,
    /// The total with Indian digit grouping and the rupee sign, for the tooltip.
    pub value_text: String,
    /// Height as a share of the tallest bar, from 0 to 1. Drawing only.
    pub share: f32,
    /// `true` for a month that is not over yet; drawn hatched.
    pub to_date: bool,
}

/// The total as the tooltip writes it: `₹13,40,000.00`, or `-₹500.00` when negative.
fn value_text(value: Paise) -> String {
    match value.checked_abs() {
        Ok(abs) if value.is_negative() => format!("-\u{20B9}{}", format::amount(abs)),
        Ok(abs) => format!("\u{20B9}{}", format::amount(abs)),
        Err(_) => "amount out of range".to_owned(),
    }
}

/// The bars for `months`, in the order given. A month with no sales, or with a net debit, has a
/// share of 0; when no month has sales every share is 0.
#[must_use]
#[allow(
    clippy::float_arithmetic,
    clippy::cast_precision_loss,
    reason = "a bar's height as a share of the tallest; drawing only, no displayed figure"
)]
pub fn bars(months: &[MonthSales]) -> Vec<Bar> {
    bars_in(months, &Tr::default())
}

/// The bars for `months` with the month words of `tr`.
#[must_use]
#[allow(
    clippy::float_arithmetic,
    clippy::cast_precision_loss,
    reason = "a bar's height as a share of the tallest; drawing only, no displayed figure"
)]
pub fn bars_in(months: &[MonthSales], tr: &Tr) -> Vec<Bar> {
    let tallest = months.iter().map(|m| m.sales.get()).max().unwrap_or(0);
    months
        .iter()
        .map(|m| {
            let share = if tallest > 0 && m.sales.get() > 0 {
                m.sales.get() as f32 / tallest as f32
            } else {
                0.0
            };
            Bar {
                label: format::month_abbrev_in(m.month_start.month(), tr),
                value: m.sales,
                value_text: value_text(m.sales),
                share,
                to_date: m.to_date,
            }
        })
        .collect()
}

/// A line of the chart's scale: its words and its height as a share of the tallest bar.
#[derive(Debug, Clone, PartialEq)]
pub struct Tick {
    /// The round amount, in whole rupees with Indian digit grouping.
    pub label: String,
    /// Height as a share of the tallest bar. Drawing only.
    pub share: f32,
}

/// The scale beside `bars`: zero and up to three round amounts (1, 2 or 5 and zeros) that the
/// tallest bar reaches (UX review F-43). A scale, not a figure of the books.
#[must_use]
#[allow(
    clippy::float_arithmetic,
    clippy::cast_precision_loss,
    reason = "a line's height as a share of the tallest bar; drawing only"
)]
pub fn ticks(bars: &[Bar]) -> Vec<Tick> {
    let tallest = bars.iter().map(|b| b.value.get()).max().unwrap_or(0) / 100;
    if tallest <= 0 {
        return Vec::new();
    }
    // The smallest round step that needs at most three lines above zero.
    let mut step = 1_i64;
    let mut factors = [2, 5, 10].into_iter().cycle();
    let mut power = 1_i64;
    while tallest / step > 3 {
        let factor = factors.next().unwrap_or(10);
        step = power.saturating_mul(factor);
        if factor == 10 {
            power = step;
        }
    }
    (0..=tallest / step)
        .map(|n| {
            let rupees = n * step;
            Tick {
                label: format::amount(Paise::new(rupees.saturating_mul(100)))
                    .trim_end_matches(".00")
                    .to_owned(),
                share: rupees as f32 / tallest as f32,
            }
        })
        .collect()
}

/// The chart in words, for a screen reader: its span and its highest month.
#[must_use]
pub fn in_words(bars: &[Bar], tr: &Tr) -> String {
    let title = tr.lit("Sales by month, before GST");
    let (Some(first), Some(last), Some(top)) = (
        bars.first(),
        bars.last(),
        bars.iter().max_by_key(|b| b.value),
    ) else {
        return title;
    };
    tr.tf(
        "home.chart.in_words",
        &[
            ("title", &title),
            ("from", &first.label),
            ("to", &last.label),
            ("month", &top.label),
            ("value", &top.value_text),
        ],
    )
}

/// The words at the right of the chart title: where the figures come from, and which month is
/// still open ("From posted vouchers · November to date (hatched)").
#[must_use]
pub fn caption(months: &[MonthSales]) -> String {
    caption_in(months, &Tr::default())
}

/// The caption in the words of `tr`.
#[must_use]
pub fn caption_in(months: &[MonthSales], tr: &Tr) -> String {
    match months.iter().rev().find(|m| m.to_date) {
        Some(open) => tr.tf(
            "home.chart.caption_open",
            &[(
                "month",
                &format::month_name_in(open.month_start.month(), tr),
            )],
        ),
        None => tr.t("home.chart.source"),
    }
}

/// What the chart card shows.
#[derive(Debug, Clone, PartialEq)]
pub enum Chart {
    /// The bars and the words beside the title.
    Bars {
        /// The bars, oldest month first.
        bars: Vec<Bar>,
        /// The caption ([`caption`]).
        caption: String,
    },
    /// The engine could not give the series; this says why.
    Unsupported(String),
}

/// The chart for the engine's monthly series.
#[must_use]
pub fn chart_of(series: &ledgerly_core::Outcome<Vec<MonthSales>>) -> Chart {
    chart_of_in(series, &Tr::default())
}

/// The chart for the engine's monthly series, in the words of `tr`.
#[must_use]
pub fn chart_of_in(series: &ledgerly_core::Outcome<Vec<MonthSales>>, tr: &Tr) -> Chart {
    match series {
        ledgerly_core::Outcome::Value(months) => Chart::Bars {
            bars: bars_in(months, tr),
            caption: caption_in(months, tr),
        },
        ledgerly_core::Outcome::Unsupported(u) => {
            Chart::Unsupported(format!("{}: {}", u.what, u.reason))
        }
    }
}
