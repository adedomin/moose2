/* Copyright (C) 2025  Anthony DeDominic
 *
 * This program is free software: you can redistribute it and/or modify
 * it under the terms of the GNU General Public License as published by
 * the Free Software Foundation, either version 3 of the License, or
 * (at your option) any later version.
 *
 * This program is distributed in the hope that it will be useful,
 * but WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 * GNU General Public License for more details.
 *
 * You should have received a copy of the GNU General Public License
 * along with this program.  If not, see <https://www.gnu.org/licenses/>.
 */

use crate::{
    model::{
        color::{EXTENDED_COLORS, RGBA, TRANSPARENT},
        moose::Moose,
    },
    render::helpers::trim_moose,
};
use std::io::Write as _;

const IRC_BOLD: &str = "\x02";
const IRC_LINE_END: &[u8] = b"\n";

fn pixel_irc(buf: &mut Vec<u8>, pixel: u8, rep: usize) {
    let pixel = if pixel == TRANSPARENT {
        buf.push(b'\x03');
        b' '
    } else {
        write!(buf, "\x03{0},{0}", pixel).unwrap(); // infallible
        b'@'
    };
    buf.extend(std::iter::repeat_n(pixel, rep));
}

const TERM_BOLD: &str = "\x1b[1m";
const TERM_BOLD_END: &str = "\x1b[0m";
const TERM_LINE_END: &[u8] = b"\x1b[0m\n";

fn pixel_term(buf: &mut Vec<u8>, pixel: u8, rep: usize) {
    if pixel == TRANSPARENT {
        buf.extend_from_slice(b"\x1b[0m");
    } else {
        let RGBA(r, g, b, _) = EXTENDED_COLORS[pixel as usize];
        write!(buf, "\x1b[48;2;{r};{g};{b}m").unwrap();
    }
    buf.extend(std::iter::repeat_n(b' ', rep));
}

fn format_info(buf: &mut Vec<u8>, moose: &Moose, bold_start: &'static str, bold_end: &'static str) {
    write!(buf, "{bold_start}{}{bold_end}", moose.name).unwrap();
    if let Some(disp) = moose.author.clone().displayable() {
        write!(buf, " by {bold_start}{disp}{bold_end}").unwrap();
    }
    if moose.upvotes > 0 {
        write!(buf, " \u{2bc5}{}", moose.upvotes).unwrap();
    }
    writeln!(buf, " created {}", moose.created.date()).unwrap();
}

macro_rules! impl_line {
    ($fn_name:ident,$pix_fn:ident, $line_end:ident, $bold_start:ident, $bold_end:ident) => {
        pub fn $fn_name(moose: &Moose) -> Vec<u8> {
            let mut buf = vec![];
            for row in trim_moose(moose) {
                for run in row.chunk_by(|a, b| a == b) {
                    $pix_fn(&mut buf, run[0], run.len())
                }
                buf.extend_from_slice($line_end);
            }
            format_info(&mut buf, moose, $bold_start, $bold_end);
            buf
        }
    };
}

impl_line!(moose_irc, pixel_irc, IRC_LINE_END, IRC_BOLD, IRC_BOLD);
impl_line!(
    moose_term,
    pixel_term,
    TERM_LINE_END,
    TERM_BOLD,
    TERM_BOLD_END
);
