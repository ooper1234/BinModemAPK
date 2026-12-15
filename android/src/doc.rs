//! A document to fax: a picture or a PDF, made into fax pages.
//!
//! Every page is drawn into sRGB at the width of the fax line, 1728 pels to
//! 215 mm, and kept so. From that come the pages the modem sends: black and
//! white at standard or fine resolution, by a threshold for text or by
//! error diffusion for photographs, and -- for a far end that reads JPEG --
//! the same page in greyscale or colour.

use fax::page::{PELS_PER_MM, Page, Resolution, WIDTH};

/// The most pages of a PDF that are sent.
const MOST_PAGES: usize = 50;
/// A4's length, in millimetres: the longest a page is drawn.
const A4_MM: f64 = 297.0;
/// Points to a millimetre in a PDF.
const POINTS_PER_MM: f64 = 72.0 / 25.4;

/// How the page's tone is sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tone {
    /// Black and white, by a threshold: text and line drawings.
    #[default]
    Text,
    /// Black and white, with the greys made of dots: photographs.
    Photo,
    /// Greyscale JPEG, where the far end reads it.
    Grey,
    /// Colour JPEG, where the far end reads it.
    Colour,
}

impl Tone {
    pub const ALL: [Tone; 4] = [Tone::Text, Tone::Photo, Tone::Grey, Tone::Colour];

    pub fn name(self) -> &'static str {
        match self {
            Tone::Text => "Text",
            Tone::Photo => "Photo",
            Tone::Grey => "Grey",
            Tone::Colour => "Colour",
        }
    }

    pub fn jpeg(self) -> bool {
        matches!(self, Tone::Grey | Tone::Colour)
    }
}

/// One sheet, in its colours, 1728 pels across and square pels down.
#[derive(Clone)]
pub struct Sheet {
    pub height: usize,
    pub rgb: Vec<u8>,
}

/// A document, ready to send.
#[derive(Clone)]
pub struct Document {
    pub name: String,
    pub sheets: Vec<Sheet>,
}

impl std::fmt::Debug for Document {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Document({}, {} sheets)", self.name, self.sheets.len())
    }
}

impl Document {
    /// Read a picture or a PDF.
    pub fn open(path: &std::path::Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let sheets = if bytes.starts_with(b"%PDF") { pdf(bytes)? } else { vec![picture(&bytes)?] };
        Ok(Self { name, sheets })
    }

    /// The pages the modem sends, black and white, and the same pages as
    /// pictures when the tone asks for JPEG.
    pub fn pages(&self, resolution: Resolution, tone: Tone) -> (Vec<Page>, Vec<Option<fax::picture::Picture>>) {
        let pages = self.sheets.iter().map(|s| bilevel(s, resolution, tone == Tone::Photo || tone.jpeg())).collect();
        let pictures = if tone.jpeg() {
            self.sheets
                .iter()
                .map(|s| {
                    let p = fax::picture::Picture::of_rgb(WIDTH, &s.rgb);
                    Some(if tone == Tone::Grey { p.lightness() } else { p })
                })
                .collect()
        } else {
            Vec::new()
        };
        (pages, pictures)
    }
}

/// A picture file onto a sheet: as wide as the line, and shrunk to an A4's
/// length if it is longer than that.
fn picture(bytes: &[u8]) -> Result<Sheet, String> {
    let image = image::load_from_memory(bytes).map_err(|e| format!("not a picture this can read: {e}"))?;
    let rgb = image.to_rgb8();
    let (w, h) = rgb.dimensions();
    if w == 0 || h == 0 {
        return Err("the picture is empty".to_owned());
    }
    Ok(fit(w as usize, h as usize, |x, y| {
        let p = rgb.get_pixel(x as u32, y as u32);
        [p[0], p[1], p[2]]
    }))
}

/// Pixels onto a sheet 1728 wide, square pels, centred across and no longer
/// than A4.
fn fit(w: usize, h: usize, at: impl Fn(usize, usize) -> [u8; 3]) -> Sheet {
    let most = (A4_MM * PELS_PER_MM) as usize;
    let scale = (WIDTH as f64 / w as f64).min(most as f64 / h as f64);
    let across = ((w as f64 * scale).round() as usize).clamp(1, WIDTH);
    let height = ((h as f64 * scale).round() as usize).clamp(1, most);
    let left = (WIDTH - across) / 2;
    let mut rgb = vec![255u8; WIDTH * height * 3];
    for y in 0..height {
        let sy = ((y as f64 + 0.5) / scale) as usize;
        for x in 0..across {
            let sx = ((x as f64 + 0.5) / scale) as usize;
            let p = at(sx.min(w - 1), sy.min(h - 1));
            let to = (y * WIDTH + left + x) * 3;
            rgb[to..to + 3].copy_from_slice(&p);
        }
    }
    Sheet { height, rgb }
}

/// A PDF's pages onto sheets, drawn by hayro.
fn pdf(bytes: Vec<u8>) -> Result<Vec<Sheet>, String> {
    use hayro::hayro_interpret::InterpreterSettings;
    use hayro::hayro_syntax::Pdf;
    use hayro::{RenderCache, RenderSettings};
    let drawn = std::panic::catch_unwind(move || {
        let pdf = Pdf::new(std::sync::Arc::new(bytes)).map_err(|_| "not a PDF this can read".to_owned())?;
        let cache = RenderCache::new();
        let settings = InterpreterSettings::default();
        let mut sheets = Vec::new();
        for page in pdf.pages().iter().take(MOST_PAGES) {
            let (wide, _) = page.render_dimensions();
            // The page's width onto the line's 1728 pels.
            let scale = (WIDTH as f64 / f64::from(wide).max(1.0)) as f32;
            let pixmap = hayro::render(
                page,
                &cache,
                &settings,
                &RenderSettings {
                    x_scale: scale,
                    y_scale: scale,
                    width: None,
                    height: None,
                    bg_color: hayro::vello_cpu::color::palette::css::WHITE,
                },
            );
            let (w, h) = (usize::from(pixmap.width()), usize::from(pixmap.height()));
            let data = pixmap.data();
            sheets.push(fit(w, h, |x, y| {
                let p = data[y * w + x];
                [p.r, p.g, p.b]
            }));
        }
        if sheets.is_empty() {
            return Err("the PDF has no pages".to_owned());
        }
        Ok(sheets)
    });
    drawn.unwrap_or_else(|_| Err("the PDF could not be drawn".to_owned()))
}

/// Lightness, 0 black to 255 white.
fn grey(p: &[u8]) -> f32 {
    0.299 * f32::from(p[0]) + 0.587 * f32::from(p[1]) + 0.114 * f32::from(p[2])
}

/// A sheet in black and white at a fax resolution: each scan line the sheet's
/// rows it covers, averaged, and then thresholded or diffused.
fn bilevel(sheet: &Sheet, resolution: Resolution, diffuse: bool) -> Page {
    // Square pels are 8.04 to the millimetre down; a scan line is 3.85 or 7.7.
    let rows_per_line = PELS_PER_MM / resolution.lines_per_mm();
    let lines = ((sheet.height as f64 / rows_per_line).round() as usize).clamp(1, resolution.lines());
    let mut values = vec![0f32; WIDTH * lines];
    for line in 0..lines {
        let from = (line as f64 * rows_per_line) as usize;
        let to = (((line + 1) as f64 * rows_per_line) as usize).clamp(from + 1, sheet.height);
        for x in 0..WIDTH {
            let mut sum = 0.0;
            for y in from..to {
                let i = (y * WIDTH + x) * 3;
                sum += grey(&sheet.rgb[i..i + 3]);
            }
            values[line * WIDTH + x] = sum / (to - from) as f32;
        }
    }
    let mut out = Vec::with_capacity(lines);
    for y in 0..lines {
        let mut row = vec![false; WIDTH];
        for x in 0..WIDTH {
            let v = values[y * WIDTH + x];
            let ink = v < 128.0;
            row[x] = ink;
            if diffuse {
                // Floyd and Steinberg's weights.
                let err = v - if ink { 0.0 } else { 255.0 };
                if x + 1 < WIDTH {
                    values[y * WIDTH + x + 1] += err * 7.0 / 16.0;
                }
                if y + 1 < lines {
                    if x > 0 {
                        values[(y + 1) * WIDTH + x - 1] += err * 3.0 / 16.0;
                    }
                    values[(y + 1) * WIDTH + x] += err * 5.0 / 16.0;
                    if x + 1 < WIDTH {
                        values[(y + 1) * WIDTH + x + 1] += err / 16.0;
                    }
                }
            }
        }
        out.push(row);
    }
    Page { lines: out, resolution }
}

/// A bilevel page as RGB for drawing: ink black on white.
pub fn page_rgb(page: &Page) -> (usize, usize, Vec<u8>) {
    let h = page.lines.len();
    let mut rgb = Vec::with_capacity(WIDTH * h * 3);
    for row in &page.lines {
        for x in 0..WIDTH {
            let v = if row.get(x).copied().unwrap_or(false) { 0 } else { 255 };
            rgb.extend_from_slice(&[v, v, v]);
        }
    }
    (WIDTH, h, rgb)
}

/// Save RGB as a PNG.
pub fn save_png(path: &std::path::Path, w: usize, h: usize, rgb: Vec<u8>) -> Result<(), String> {
    let img = image::RgbImage::from_raw(w as u32, h as u32, rgb).ok_or("the page is the wrong size")?;
    img.save(path).map_err(|e| e.to_string())
}
