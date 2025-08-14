use clap::Parser;
use harfrust::{FontRef, GlyphBuffer, ShaperData, UnicodeBuffer};
use skrifa::{
    prelude::{LocationRef, Size},
    FontRef as SkrifaFontRef, MetadataProvider,
    string::StringId,
};
use std::fs;

#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
struct Args {
    /// The text to measure.
    #[arg(short, long)]
    text: String,

    /// The font size in pixels.
    #[arg(short, long, default_value_t = 16.0)]
    font_size: f32,

    /// The line spacing relative to the font size.
    #[arg(short, long, default_value_t = 1.2)]
    line_spacing: f32,

    /// The maximum width for the text layout.
    #[arg(short, long, default_value_t = 400.0)]
    width: f32,

    /// Path to the font file.
    #[arg(short = 'p', long, default_value = "font.ttf")]
    font_path: String,

    /// Render the text to an SVG file.
    #[arg(long)]
    render: bool,
}

fn shape(text: &str, font: &FontRef) -> GlyphBuffer {
    let data = ShaperData::new(&font);
    let shaper = data.shaper(&font).build();

    let mut buffer = UnicodeBuffer::new();
    buffer.push_str(text);
    buffer.guess_segment_properties();

    shaper.shape(buffer, &[])
}

fn get_text_width(text: &str, font: &FontRef, skrifa_font: &SkrifaFontRef, font_size: f32) -> f32 {
    let glyphs = shape(text, font);
    let upem = skrifa_font.metrics(Size::unscaled(), LocationRef::default()).units_per_em as f32;
    let scale = font_size / upem;
    glyphs.glyph_positions().iter().map(|pos| pos.x_advance).sum::<i32>() as f32 * scale
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();

    let font_data = fs::read(&args.font_path)
        .unwrap_or_else(|e| panic!("Could not read {}: {}", args.font_path, e));
    let harf_font_ref = FontRef::new(&font_data).expect("For font files to be font files!");
    let skrifa_font_ref = SkrifaFontRef::new(&font_data).expect("Fonts to be fonts");

    let metrics = skrifa_font_ref.metrics(Size::new(args.font_size), LocationRef::default());
    let line_height = (metrics.ascent - metrics.descent + metrics.leading) * args.line_spacing;

    let mut all_lines = Vec::new();
    for text_line in args.text.lines() {
        let mut lines = Vec::new();
        let mut current_line = String::new();

        // TODO: splitting whitespace may not be right for \t or others
        for word in text_line.split_whitespace() {
            let potential_line = if current_line.is_empty() {
                word.to_string()
            } else {
                format!("{} {}", current_line, word)
            };

            if get_text_width(&potential_line, &harf_font_ref, &skrifa_font_ref, args.font_size)
                <= args.width
            {
                current_line = potential_line;
            } else {
                let should_break_word = current_line.is_empty() || potential_line.contains(" ");

                if !current_line.is_empty() {
                    lines.push(current_line);
                }

                if should_break_word
                    && get_text_width(word, &harf_font_ref, &skrifa_font_ref, args.font_size)
                        > args.width
                {
                    let mut temp_word = String::new();
                    for c in word.chars() {
                        let next_temp_word = format!("{}{}", temp_word, c);
                        if !temp_word.is_empty() && get_text_width(
                            &next_temp_word,
                            &harf_font_ref,
                            &skrifa_font_ref,
                            args.font_size,
                        ) > args.width
                        {
                            lines.push(temp_word);
                            temp_word = c.to_string();
                        } else {
                            temp_word = next_temp_word;
                        }
                    }
                    current_line = temp_word;
                } else {
                    current_line = word.to_string();
                }
            }
        }
        if !current_line.is_empty() {
            lines.push(current_line);
        }
        all_lines.extend(lines);
    }

    let total_height = all_lines.len() as f32 * line_height;

    if args.render {
        let family_name = skrifa_font_ref.localized_strings(StringId::FAMILY_NAME).english_or_first().map(|name| {
            name.to_string()
        }).unwrap_or("UNKNOWN".to_owned());

        let html_content = format!(
            "<!DOCTYPE html>
<html>
<head>
<style>
@font-face {{
  font-family: '{}';
  font-style: normal;
  font-weight: 400;
  src: url({}) format('opentype');
}}
div {{
    background: red;
    font-family: {};
    font-size: {}px;
    height: {}px;
    line-height: {}px;
    white-space: pre-wrap;
    word-break: break-word;
    width: {}px;
}}
</style>
</head>
<body>
<div>{}</div>
</body>
</html>",
            family_name,
            args.font_path,
            family_name,
            args.font_size,
            total_height,
            line_height,
            args.width, args.text
        );
        
        fs::write("test.html", html_content)?;
    }
    println!("Height: {}px\nLines: {:#?}", total_height, all_lines);

    Ok(())
}
