use png::EncodingError;
use tiny_skia::{Pixmap, Color, Paint, PathBuilder, FillRule, Transform};
use kurbo::{Affine, BezPath, Rect, Shape, Point, Vec2, PathEl};
use harfrust::{GlyphBuffer, UnicodeBuffer, FontRef, ShaperData};
use std::fs;
use skrifa::{
    MetadataProvider,
    outline::{DrawSettings, OutlinePen},
    prelude::{LocationRef, Size},
};


struct PathPen {
    transform: Affine,
    path: BezPath,
}

impl Default for PathPen {
    fn default() -> Self {
        // flip y because fonts are y-up and svg is y-down
        Self {
            transform: Affine::FLIP_Y,
            path: Default::default(),
        }
    }
}

impl OutlinePen for PathPen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.path.move_to(
            self.transform
                * Point {
                    x: x.into(),
                    y: y.into(),
                },
        );
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.path.line_to(
            self.transform
                * Point {
                    x: x.into(),
                    y: y.into(),
                },
        );
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        self.path.quad_to(
            self.transform
                * Point {
                    x: cx0.into(),
                    y: cy0.into(),
                },
            self.transform
                * Point {
                    x: x.into(),
                    y: y.into(),
                },
        );
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.path.curve_to(
            self.transform
                * Point {
                    x: cx0.into(),
                    y: cy0.into(),
                },
            self.transform
                * Point {
                    x: cx1.into(),
                    y: cy1.into(),
                },
            self.transform
                * Point {
                    x: x.into(),
                    y: y.into(),
                },
        );
    }

    fn close(&mut self) {
        self.path.close_path();
    }
}

fn with_margin(rect: Rect, multiplier: f64) -> Rect {
    let margin = rect.width().min(rect.height()) * multiplier;
    rect.inflate(margin, margin)
}

fn shape(text: &str, font: &FontRef) -> GlyphBuffer {
    let data = ShaperData::new(&font);
    let shaper = data
        .shaper(&font)
        // .instance(instance.as_ref())
        // .point_size(args.font_ptem)
        .build();

    let mut buffer = UnicodeBuffer::new();
    buffer.push_str(text);
    buffer.guess_segment_properties();

    shaper.shape(buffer, &[])
}

fn path_for_text(font_path: &str, text: &str) -> BezPath {
    let font_data = fs::read(font_path).unwrap_or_else(|e| panic!("Could not read {font_path}: {e}"));
    let harf_font_ref = FontRef::new(&font_data).expect("For font files to be font files!");
    let skrifa_font_ref = skrifa::FontRef::new(&font_data).expect("Fonts to be fonts");

    // Draw an SVG of it
    let outlines = skrifa_font_ref.outline_glyphs();
    let mut pen = PathPen::default();

    let metrics = skrifa_font_ref.metrics(Size::unscaled(), LocationRef::default());
    let line_height = metrics.ascent - metrics.descent + metrics.leading;

    for (line_num, text) in text.lines().enumerate() {
        let mut line_pen = PathPen::default();
        line_pen.transform = Affine::translate(Vec2 {
            x: 0.0,
            y: (-line_height * line_num as f32).into(),
        }) * line_pen.transform;

        let glyphs = shape(&text, &harf_font_ref);

        for (glyph_info, pos) in glyphs.glyph_infos().iter().zip(glyphs.glyph_positions()) {
            let glyph = outlines
                .get(glyph_info.glyph_id.into())
                .expect("Glyphs to exist!");
            glyph
                .draw(
                    DrawSettings::unhinted(Size::unscaled(), LocationRef::default()),
                    &mut line_pen,
                )
                .expect("To draw!");

            line_pen.transform = line_pen.transform.then_translate(Vec2 {
                x: pos.x_advance.into(),
                y: pos.y_advance.into(),
            });
        }
        pen.path.extend(line_pen.path);
    }

    pen.path
}

fn draw_svg(sample: &BezPath, viewbox: Rect) -> String {
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" version=\"1.1\" viewBox=\"{} {} {} {}\">\n",
        viewbox.min_x(),
        viewbox.min_y(),
        viewbox.width(),
        viewbox.height()
    );
    svg.push_str("  <path d=\"");
    svg.push_str(&sample.to_svg());
    svg.push_str("\" />\n");
    svg += "</svg>";
    svg
}

fn draw_png(
    pixmap: &mut Pixmap,
    fill: Color,
    backdrop: Color,
    path: BezPath,
) -> Result<Vec<u8>, EncodingError> {
    // https://github.com/linebender/tiny-skia/blob/main/examples/fill.rs basically
    pixmap.fill(backdrop);

    let mut paint = Paint::default();
    paint.set_color(fill);
    let path = {
        let mut pb = PathBuilder::new();
        for el in path {
            match el {
                PathEl::MoveTo(p) => pb.move_to(p.x as f32, p.y as f32),
                PathEl::LineTo(p) => pb.line_to(p.x as f32, p.y as f32),
                PathEl::QuadTo(c0, p) => {
                    pb.quad_to(c0.x as f32, c0.y as f32, p.x as f32, p.y as f32)
                }
                PathEl::CurveTo(c0, c1, p) => pb.cubic_to(
                    c0.x as f32,
                    c0.y as f32,
                    c1.x as f32,
                    c1.y as f32,
                    p.x as f32,
                    p.y as f32,
                ),
                PathEl::ClosePath => pb.close(),
            }
        }
        pb.finish().unwrap()
    };
    pixmap.fill_path(
        &path,
        &paint,
        FillRule::Winding,
        Transform::identity(),
        None,
    );
    pixmap.encode_png()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // --- Configuration ---
    let font_path = "font.ttf";
    let text_to_render = "hello home\nworld";
    let output_filename = "output";
    let text_color = Color::from_rgba8(255, 255, 255, 255);
    let background_color = Color::from_rgba8(20, 20, 20, 255);

    let path = path_for_text(font_path, text_to_render);

    // Add a 3% of smallest dimension as margin
    let sample_bbox = with_margin(path.bounding_box(), 0.03);

    if sample_bbox.area() == 0.0 {
        eprintln!("Nothing drawn (area 0)");
        return Ok(());
    }

    // Draw as SVG
    let svg = draw_svg(&path, sample_bbox);
    fs::write(format!("{}{}", output_filename, ".svg"), svg).expect("To write output files");
    eprintln!("Wrote SVG");

    // Draw as PNG normalized to fit within 128 vertical pixels
    let mut scaled_path = path.clone();
    // Move the bbox so minx/y are both 0 and scale so height is 128
    // TODO: this ignores font choice of vertical height, perhaps we should scale everything the same
    // e.g. apply the scale that makes the largest height fit
    let transform = Affine::translate(Vec2 {
        x: -sample_bbox.min_x(),
        y: -sample_bbox.min_y(),
    })
    .then_scale(128.0 / path.bounding_box().height());
    scaled_path.apply_affine(transform);
    let scaled_bbox = with_margin(scaled_path.bounding_box(), 0.03);
    let mut pixmap = Pixmap::new(
        scaled_bbox.width().ceil() as u32,
        scaled_bbox.height().ceil() as u32,
    )
    .unwrap_or_else(|| {
        panic!("Failed to allocate {scaled_bbox:?} pixmap")
    });
    let png =
        draw_png(&mut pixmap, text_color, background_color, scaled_path).expect("To draw png");
    fs::write(format!("{}{}", output_filename, ".png"), png).expect("To write output files");
    eprintln!("Wrote PNG");

    Ok(())
}
