//! Draws the LenDo mark (a playhead on an off-white tile) into assets/lendo.ico and assets/lendo.png.
//! Run with: cargo run --example make_icon

use image::codecs::ico::{IcoEncoder, IcoFrame};
use image::{ExtendedColorType, Rgba, RgbaImage};

fn inside_rounded(x: f32, y: f32, s: f32, r: f32) -> bool {
    let cx = x.clamp(r, s - r);
    let cy = y.clamp(r, s - r);
    (x - cx).powi(2) + (y - cy).powi(2) <= r * r
}

fn render(size: u32) -> RgbaImage {
    let ss = 4; // supersampling
    let s = size as f32;
    let mut img = RgbaImage::new(size, size);
    let pad = s * 0.06;
    let tile = s - pad * 2.0;
    let radius = tile * 0.24;
    let cx = s / 2.0;
    for py in 0..size {
        for px in 0..size {
            let mut acc = [0f32; 4];
            for sy in 0..ss {
                for sx in 0..ss {
                    let x = px as f32 + (sx as f32 + 0.5) / ss as f32;
                    let y = py as f32 + (sy as f32 + 0.5) / ss as f32;
                    let lx = x - pad;
                    let ly = y - pad;
                    let mut c = [0.0, 0.0, 0.0, 0.0];
                    if inside_rounded(lx, ly, tile, radius) {
                        c = [237.0, 237.0, 237.0, 255.0];
                        // stem
                        let stem_w = tile * 0.09;
                        if (x - cx).abs() <= stem_w / 2.0 && y >= pad + tile * 0.40 && y <= pad + tile * 0.80 {
                            c = [20.0, 20.0, 22.0, 255.0];
                        }
                        // ember cap: a downward triangle
                        let top = pad + tile * 0.20;
                        let h = tile * 0.26;
                        let half = tile * 0.22;
                        if y >= top && y <= top + h {
                            let t = (y - top) / h;
                            if (x - cx).abs() <= half * (1.0 - t) {
                                c = [255.0, 122.0, 69.0, 255.0];
                            }
                        }
                    }
                    for k in 0..4 {
                        acc[k] += c[k];
                    }
                }
            }
            let n = (ss * ss) as f32;
            let a = acc[3] / n;
            let px_c = if a > 0.0 { [acc[0] / acc[3] * 255.0, acc[1] / acc[3] * 255.0, acc[2] / acc[3] * 255.0, a] } else { [0.0; 4] };
            img.put_pixel(px, py, Rgba([px_c[0] as u8, px_c[1] as u8, px_c[2] as u8, px_c[3] as u8]));
        }
    }
    img
}

fn main() {
    std::fs::create_dir_all("assets").unwrap();
    let sizes = [16u32, 24, 32, 48, 64, 128, 256];
    let frames: Vec<IcoFrame> = sizes
        .iter()
        .map(|&s| {
            let img = render(s);
            IcoFrame::as_png(img.as_raw(), s, s, ExtendedColorType::Rgba8).unwrap()
        })
        .collect();
    let file = std::fs::File::create("assets/lendo.ico").unwrap();
    IcoEncoder::new(file).encode_images(&frames).unwrap();
    render(512).save("assets/lendo.png").unwrap();
    println!("wrote assets/lendo.ico and assets/lendo.png");
}
