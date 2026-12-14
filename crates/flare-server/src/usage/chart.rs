//! The usage page's weekly chart: documents shared and people who shared
//! in each week, two lines in one SVG drawn on the server. The second line
//! is dashed as well as coloured, so the two differ without colour. Each
//! line carries its name and its last value at its end, because the page
//! has no script and no tooltip; the table under the chart holds every
//! number.

use super::page::{grouped, week_label};
use flare_core::WeekCount;
use std::fmt::Write as _;

/// The plot's left and right edges and its bottom and top, in the view
/// box's units.
const LEFT: f64 = 34.0;
const RIGHT: f64 = 490.0;
const BOTTOM: f64 = 182.0;
const TOP: f64 = 12.0;

/// The view box's width. The labels after the plot's right edge need about
/// 7 units a character in the widest common sans faces, so this leaves room
/// for "Documents shared, 999,999".
const WIDTH: f64 = 680.0;

/// The space between two line-end labels before the second one moves.
const LABEL_GAP: f64 = 14.0;

/// The step between two gridlines: the first of 1, 2, 4 and 5 times a power
/// of ten that is at least `wanted`.
fn nice(wanted: u64) -> u64 {
    let mut scale = 1_u64;
    loop {
        for factor in [1, 2, 4, 5] {
            let step = factor * scale;
            if step >= wanted {
                return step;
            }
        }
        scale = scale.saturating_mul(10);
    }
}

/// The value at the top of the plot and the step between gridlines: at
/// most five gridlines, the top at or above `most`. With nothing to plot
/// the axis runs from 0 to 4.
pub(crate) fn axis(most: u64) -> (u64, u64) {
    if most == 0 {
        return (4, 4);
    }
    let step = nice(most.div_ceil(4));
    (most.div_ceil(step) * step, step)
}

#[expect(
    clippy::cast_precision_loss,
    reason = "a chart position needs no more precision than f64 holds for any count a store reaches"
)]
fn as_f64(number: u64) -> f64 {
    number as f64
}

/// The x of week `index` of `count`.
fn x(index: usize, count: usize) -> f64 {
    if count < 2 {
        return LEFT;
    }
    LEFT + (RIGHT - LEFT) * as_f64(index as u64) / as_f64((count - 1) as u64)
}

/// The y of `value` on an axis whose top is `top`.
fn y(value: u64, top: u64) -> f64 {
    BOTTOM - (BOTTOM - TOP) * as_f64(value) / as_f64(top.max(1))
}

/// One line, its end mark and its label.
fn series(out: &mut String, values: &[u64], top: u64, (class, name): (&str, &str), label_y: f64) {
    let points: Vec<String> = values
        .iter()
        .enumerate()
        .map(|(index, value)| format!("{:.1},{:.1}", x(index, values.len()), y(*value, top)))
        .collect();
    let _ = write!(
        out,
        "<polyline points=\"{}\" class=\"{class}\"/>",
        points.join(" ")
    );
    if let Some(last) = values.last() {
        let end = x(values.len().saturating_sub(1), values.len());
        let _ = write!(
            out,
            "<circle cx=\"{end:.1}\" cy=\"{:.1}\" r=\"3\" class=\"{class}d\"/><text x=\"{:.1}\" y=\"{label_y:.1}\" class=\"line-end {class}t\">{name}, {}</text>",
            y(*last, top),
            end + 10.0,
            grouped(*last),
        );
    }
}

/// The chart of `weeks`.
pub(crate) fn svg(weeks: &[WeekCount]) -> String {
    let documents: Vec<u64> = weeks.iter().map(|week| week.documents).collect();
    let sharers: Vec<u64> = weeks.iter().map(|week| week.sharers).collect();
    let most = documents.iter().chain(&sharers).copied().max().unwrap_or(0);
    let (top, step) = axis(most);
    let mut out = format!(
        "<svg class=\"chart\" viewBox=\"0 0 {WIDTH} 210\" role=\"img\" aria-label=\"Documents shared and people who shared, each week, for the last 12 complete weeks\">",
    );
    let mut tick = 0;
    while tick <= top {
        let at = y(tick, top);
        let _ = write!(
            out,
            "<line x1=\"{LEFT}\" x2=\"{RIGHT}\" y1=\"{at:.1}\" y2=\"{at:.1}\" class=\"grid\"/><text x=\"26\" y=\"{:.1}\" text-anchor=\"end\" class=\"ax\">{}</text>",
            at + 4.0,
            grouped(tick),
        );
        tick += step;
    }
    let last = weeks.len().saturating_sub(1);
    for (index, week) in weeks.iter().enumerate() {
        if index % 4 == 0 || index == last {
            let _ = write!(
                out,
                "<text x=\"{:.1}\" y=\"202\" text-anchor=\"middle\" class=\"ax\">{}</text>",
                x(index, weeks.len()),
                week_label(week.start.as_secs()),
            );
        }
    }
    let first_label = y(documents.last().copied().unwrap_or(0), top) + 4.0;
    let mut second_label = y(sharers.last().copied().unwrap_or(0), top) + 4.0;
    if (second_label - first_label).abs() < LABEL_GAP {
        second_label = if first_label - 18.0 >= TOP + 4.0 {
            first_label - 18.0
        } else {
            first_label + 18.0
        };
    }
    series(
        &mut out,
        &documents,
        top,
        ("s1", "Documents shared"),
        first_label,
    );
    series(
        &mut out,
        &sharers,
        top,
        ("s2", "People who shared"),
        second_label,
    );
    out.push_str("</svg>");
    out
}

#[cfg(test)]
mod tests;
