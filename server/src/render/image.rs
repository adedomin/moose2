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

use miniz_oxide::deflate::CompressionLevel;

use crate::{
    model::{
        PIX_FMT_HEIGHT, PIX_FMT_WIDTH,
        color::{EXTENDED_COLORS, RGBA, TRANSPARENT},
        moose::Moose,
    },
    render::helpers::trim_moose,
};

const PNG_MAGIC: &[u8] = &[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
const TRNS: &[u8] = &[
    0, 0, 0, 0x01, 0x74, 0x52, 0x4E, 0x53, 0, 0x40, 0xE6, 0xD8, 0x66,
];
const IEND: &[u8] = &[0, 0, 0, 0, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82];

/// To reduce the size of the PLTE, we recolor the moose with only the colors actually used.
fn recolor_image(mut image: Vec<&[u8]>) -> (Vec<Vec<u8>>, Vec<u8>) {
    let mut cmap = [0; EXTENDED_COLORS.len()];
    // find used colors
    image
        .iter()
        .flat_map(|row| row.iter())
        .for_each(|pix| cmap[*pix as usize] = 1);
    // filter out unused
    let mut palette = cmap
        .iter()
        .enumerate()
        .filter_map(|(i, pix)| (*pix == 1).then_some(i as u8))
        .collect::<Vec<u8>>();
    let pallen = palette.len();
    // move transparent to front.
    // so our tRNS can be one byte.
    // if it isn't a transparency color, it doesn't matter.
    // if only one color, it's a noop.
    palette.swap(0, pallen - 1);
    // now reverse map our new palette.
    palette
        .iter()
        .enumerate()
        .for_each(|(i, pix)| cmap[*pix as usize] = i as u8);
    // recolor pixels
    let nimage = image
        .drain(..)
        .map(|row| row.iter().map(|pix| cmap[*pix as usize]).collect())
        .collect();
    (nimage, palette)
}

/// PNG row start indicates filter type. We never use this feature.
const FILTER_NONE: u8 = 0;

/// Generate the uncompressed PNG bitmap.
fn draw_bitmap(image: &[Vec<u8>], dim_x: usize, dim_y: usize) -> Vec<u8> {
    let width = PIX_FMT_WIDTH * dim_x;
    let height = PIX_FMT_HEIGHT * dim_y;
    let bitmap_len =
        dim_x * dim_y * PIX_FMT_WIDTH * PIX_FMT_HEIGHT + height /* filter bits */;
    let mut bitmap = Vec::with_capacity(bitmap_len);
    let mut scanline = vec![FILTER_NONE; width + 1];
    for row in image {
        let (chunks, &mut []) = scanline[1..].as_chunks_mut::<PIX_FMT_WIDTH>() else {
            unreachable!()
        };
        for (chunk, &pix) in chunks.iter_mut().zip(row) {
            chunk.fill(pix);
        }
        for _ in 0..PIX_FMT_HEIGHT {
            bitmap.extend_from_slice(&scanline);
        }
    }
    bitmap
}

fn gen_plte(mut palette: Vec<u8>) -> Vec<u8> {
    palette
        .drain(..)
        .flat_map(|pix| {
            let RGBA(r, g, b, _) = EXTENDED_COLORS[pix as usize];
            [r, g, b]
        })
        .collect()
}

const IHDR: &[u8] = b"IHDR";
const IHDR_SIZ: u32 = 13;
const EIGHT_BPP: u8 = 8;
const PALETTE_TYPE: u8 = 0x3;
const PLTE: &[u8] = b"PLTE";
const IDAT: &[u8] = b"IDAT";

pub fn draw_png(w: u32, h: u32, plte: Vec<u8>, has_trns: bool, zimg: Vec<u8>) -> Vec<u8> {
    let mut buf = Vec::with_capacity(4096);
    macro_rules! write_crc {
        ($off:ident) => {
            // note, the CRC does not include the length!
            let crc = crc32fast::hash(&buf[$off + 4..]);
            buf.extend(crc.to_be_bytes());
        };
    }
    buf.extend(PNG_MAGIC);

    let off = buf.len();
    buf.extend(IHDR_SIZ.to_be_bytes());
    buf.extend(IHDR);
    buf.extend(w.to_be_bytes());
    buf.extend(h.to_be_bytes());
    buf.push(EIGHT_BPP); // bit depth
    buf.push(PALETTE_TYPE); // color type
    buf.extend([0, 0, 0]); // unused: commpression method, filter method and interlacing.
    write_crc!(off);

    let off = buf.len();
    buf.extend((plte.len() as u32).to_be_bytes());
    buf.extend(PLTE);
    buf.extend(plte);
    write_crc!(off);

    // there is only one transparent color.
    if has_trns {
        buf.extend(TRNS);
    }

    let off = buf.len();
    buf.extend((zimg.len() as u32).to_be_bytes());
    buf.extend(IDAT);
    buf.extend(zimg);
    write_crc!(off);

    buf.extend(IEND);
    buf
}

/// Given a moose, returns an encoded PNG rendering.
pub fn moose_png(moose: &Moose) -> Vec<u8> {
    let trimmed = trim_moose(&moose.image, &moose.dimensions);
    let (dim_x, dim_y) = trimmed
        .first()
        .map(|row| (row.len(), trimmed.len()))
        .expect("trim_moose always returns at least one pixel.");
    let (image, palette) = recolor_image(trimmed);
    let bitmap = draw_bitmap(&image, dim_x, dim_y);
    let bitmap = miniz_oxide::deflate::compress_to_vec_zlib(
        &bitmap,
        CompressionLevel::BestCompression as u8,
    );
    let trns = palette[0] == TRANSPARENT;
    let plte = gen_plte(palette);

    // Create the PNG
    draw_png(
        (PIX_FMT_WIDTH * dim_x) as u32,
        (PIX_FMT_HEIGHT * dim_y) as u32,
        plte,
        trns,
        bitmap,
    )
}
