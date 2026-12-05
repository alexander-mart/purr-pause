//! Russian break captions from [`RhythmSnapshot`] onto the pixel buffer.

use crate::rhythm::{
    BreakKind, BreakPresentation, Phase2Entry, RhythmSnapshot,
};

use super::font;

const MARGIN_X: u32 = 6;
const LINE1_Y: u32 = 6;
const LINE2_Y: u32 = 26;

/// Compose two short Russian lines and draw them at the top of the frame.
pub fn draw_break_captions(buf: &mut [u32], width: u32, height: u32, snap: &RhythmSnapshot) {
    let (line1, line2) = caption_lines(snap);
    let (line1_y, line2_y) = if width <= 260 {
        (LINE1_Y, LINE2_Y)
    } else {
        (LINE1_Y * 3, LINE2_Y * 3)
    };
    let next = font::draw_text(buf, width, height, MARGIN_X, line1_y, &line1);
    let line2_at = next.max(line2_y);
    font::draw_text(buf, width, height, MARGIN_X, line2_at, &line2);
}

fn caption_lines(snap: &RhythmSnapshot) -> (String, String) {
    let e = snap.break_elapsed_secs;
    let t = snap.break_total_secs;
    let rem = t.saturating_sub(e);
  match snap.presentation {
        BreakPresentation::None => (String::new(), String::new()),
        BreakPresentation::Phase1 => {
            let why = format!(
                "Работа {}с. Перерыв {}/{}с",
                snap.small_every_secs, e, t
            );
            let action = match snap.break_kind {
                Some(BreakKind::Big) => String::from("Большой перерыв — отойдите дольше"),
                Some(BreakKind::Small) | None => {
                    format!("Отойдите на {}с", rem)
                }
            };
            (why, action)
        }
        BreakPresentation::Phase2 => {
            let why = match snap.phase2_entry {
                Some(Phase2Entry::IdleDuringPhase1) => format!(
                    "Нет ввода. Перерыв {}/{}с",
                    e, t
                ),
                Some(Phase2Entry::IgnoredUntilMaxIgnore) => format!(
                    "Игнор {}с. Перерыв {}/{}с",
                    snap.max_ignore_secs, e, t
                ),
                None => format!("Перерыв {}/{}с", e, t),
            };
            let action = String::from(
                "Уйдите от клавиатуры. Клавиша — малый экран",
            );
            (why, action)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rhythm::{BreakKind, BreakPresentation};

    #[test]
    fn phase1_small_captions() {
        let snap = RhythmSnapshot {
            presentation: BreakPresentation::Phase1,
            break_kind: Some(BreakKind::Small),
            break_elapsed_secs: 3,
            break_total_secs: 20,
            small_every_secs: 1200,
            max_ignore_secs: 300,
            phase2_entry: None,
        };
        let (a, b) = caption_lines(&snap);
        assert!(a.contains("1200"));
        assert!(a.contains("3/20"));
        assert!(b.contains("17"));
    }

    #[test]
    fn phase2_idle_caption() {
        let snap = RhythmSnapshot {
            presentation: BreakPresentation::Phase2,
            break_kind: Some(BreakKind::Small),
            break_elapsed_secs: 5,
            break_total_secs: 20,
            small_every_secs: 100,
            max_ignore_secs: 50,
            phase2_entry: Some(Phase2Entry::IdleDuringPhase1),
        };
        let (a, _) = caption_lines(&snap);
        assert!(a.starts_with("Нет ввода"));
    }
}