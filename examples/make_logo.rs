//! Crops the LEN-DO wordmark from assets/logo_src.png into assets/logo.png for the sidebar.
fn main() {
    let mut im = image::open("assets/logo_src.png").unwrap().to_rgba8();
    // drop the soft drop shadow: it only darkens, and the sidebar is already dark
    for p in im.pixels_mut() {
        let bright = p[0].max(p[1]).max(p[2]);
        if p[3] < 160 && bright < 120 {
            p[3] = 0;
        }
    }
    let (x0, y0, x1, y1) = (184, 416, 1022, 600);
    let crop = image::imageops::crop_imm(&im, x0, y0, x1 - x0, y1 - y0).to_image();
    let h = 96;
    let w = crop.width() * h / crop.height();
    let out = image::imageops::resize(&crop, w, h, image::imageops::FilterType::Lanczos3);
    out.save("assets/logo.png").unwrap();
    println!("{w}x{h}");
}
