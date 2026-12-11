use std::collections::BTreeMap;

use chrono::Utc;
use pdf_writer::{Content, Finish, Name, Pdf, Rect, Ref, Str};

use crate::{
    models::{CustomSchemeDoc, MemberRecordDto},
    schema::SERVICE_COLUMNS,
};

const PAGE_W: f32 = 842.0; // A4 Landscape width
const PAGE_H: f32 = 595.0; // A4 Landscape height
const MARGIN_L: f32 = 28.0;
const MARGIN_R: f32 = 28.0;
const CONTENT_W: f32 = PAGE_W - MARGIN_L - MARGIN_R; // 786.0

fn sanitize_pdf_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '₹' => out.push_str("Rs."),
            '–' | '—' => out.push('-'),
            '·' => out.push('|'),
            '’' | '‘' => out.push('\''),
            '“' | '”' => out.push('"'),
            '✓' | '✔' => out.push_str("Yes"),
            c if c.is_ascii() && !c.is_control() => out.push(c),
            c if c == '\n' || c == '\t' => out.push(' '),
            _ => {} // Helvetica Type1 WinAnsi cannot render Tamil/emoji directly; omit non-ASCII cleanly
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        return s.to_string();
    }
    if max_chars <= 3 {
        return s.chars().take(max_chars).collect();
    }
    let prefix: String = s.chars().take(max_chars - 3).collect();
    format!("{prefix}...")
}

fn wrap_text(s: &str, max_chars: usize, max_lines: usize) -> Vec<String> {
    if s.is_empty() {
        return vec!["-".to_string()];
    }
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in s.split_whitespace() {
        if current.is_empty() {
            current = truncate_chars(word, max_chars);
        } else if current.chars().count() + 1 + word.chars().count() <= max_chars {
            current.push(' ');
            current.push_str(word);
        } else {
            lines.push(current);
            if lines.len() >= max_lines {
                if let Some(last) = lines.last_mut() {
                    *last = truncate_chars(last, max_chars.saturating_sub(3).max(4));
                    if !last.ends_with("...") {
                        last.push_str("...");
                    }
                }
                return lines;
            }
            current = truncate_chars(word, max_chars);
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    if lines.is_empty() {
        lines.push("-".to_string());
    }
    lines
}

fn draw_rect(content: &mut Content, rect: (f32, f32, f32, f32), rgb: (f32, f32, f32)) {
    let (x, y, w, h) = rect;
    content.save_state();
    content.set_fill_rgb(rgb.0, rgb.1, rgb.2);
    content.rect(x, y, w, h);
    content.fill_nonzero();
    content.restore_state();
}

fn draw_text(
    content: &mut Content,
    font: &str,
    size: f32,
    x: f32,
    y: f32,
    text: &str,
    rgb: (f32, f32, f32),
) {
    let clean = sanitize_pdf_text(text);
    content.save_state();
    content.begin_text();
    content.set_font(Name(font.as_bytes()), size);
    content.set_fill_rgb(rgb.0, rgb.1, rgb.2);
    content.next_line(x, y);
    content.show(Str(clean.as_bytes()));
    content.end_text();
    content.restore_state();
}

fn summarize_services(record: &MemberRecordDto, custom_schemes: &[CustomSchemeDoc]) -> String {
    let mut items = Vec::new();
    for col in SERVICE_COLUMNS {
        if let Some(entry) = record.services.get(col.key)
            && entry.received
        {
            if let Some(ref detail) = entry.detail {
                items.push(format!("{}: {}", col.label, detail));
            } else {
                items.push(col.label.to_string());
            }
        }
    }
    for scheme in custom_schemes {
        if let Some(entry) = record.services.get(&scheme.key)
            && entry.received
        {
            if let Some(ref detail) = entry.detail {
                items.push(format!("{}: {}", scheme.label, detail));
            } else {
                items.push(scheme.label.clone());
            }
        }
    }
    if items.is_empty() {
        "None recorded".to_string()
    } else {
        items.join("; ")
    }
}

pub fn build_records_pdf(
    scope_title: &str,
    generated_by: &str,
    records: &[MemberRecordDto],
    custom_schemes: &[CustomSchemeDoc],
) -> Vec<u8> {
    let total_members = records.len();
    let total_milk: f64 = records.iter().map(|r| r.milk_quantity_liters).sum();
    let total_in_milk: u64 = records.iter().map(|r| r.milch_animals_in_milk as u64).sum();
    let total_dry: u64 = records.iter().map(|r| r.milch_animals_dry as u64).sum();
    let total_svcs: usize = records.iter().map(|r| r.services_count).sum();

    // Group society breakdown for Page 1 summary
    let mut society_stats: BTreeMap<String, (String, usize, f64, u64, u64, usize)> = BTreeMap::new();
    for r in records {
        let key = if r.society_code.is_empty() {
            r.village_id.clone()
        } else {
            r.society_code.clone()
        };
        let label = if r.society_name.is_empty() {
            r.village_id.clone()
        } else {
            format!("{} ({})", r.society_name, r.society_code)
        };
        let entry = society_stats.entry(key).or_insert((label, 0, 0.0, 0, 0, 0));
        entry.1 += 1;
        entry.2 += r.milk_quantity_liters;
        entry.3 += r.milch_animals_in_milk as u64;
        entry.4 += r.milch_animals_dry as u64;
        entry.5 += r.services_count;
    }

    let generated_at = Utc::now().format("%Y-%m-%d %H:%M UTC").to_string();

    // Column geometry: [Sl, Member No, Name, Society, Milk(L), Herd(IM/D), Svcs, Services Detail]
    let col_widths = [32.0, 74.0, 120.0, 130.0, 56.0, 56.0, 36.0, 282.0];
    let col_titles = [
        "Sl.",
        "Member No.",
        "Member Name",
        "Milk Society",
        "Milk (L)",
        "Herd IM/D",
        "Svcs",
        "Services Provided / Benefits (Cols 7-30 + Custom)",
    ];

    let mut page_contents: Vec<Content> = Vec::new();
    let mut y: f32;

    let start_page = |page_num: usize| -> (Content, f32) {
        let mut c = Content::new();
        // Top banner
        draw_rect(&mut c, (0.0, PAGE_H - 52.0, PAGE_W, 52.0), (0.153, 0.557, 0.804));
        draw_text(
            &mut c,
            "F2",
            14.0,
            MARGIN_L,
            PAGE_H - 25.0,
            "AAVIN MEMBADU - MADURAI | MILK PRODUCER & SERVICES REGISTER",
            (1.0, 1.0, 1.0),
        );
        draw_text(
            &mut c,
            "F1",
            9.0,
            MARGIN_L,
            PAGE_H - 40.0,
            &format!("Scope: {scope_title}  |  Generated by: {generated_by}  |  {generated_at}"),
            (0.92, 0.96, 1.0),
        );
        draw_text(
            &mut c,
            "F2",
            9.0,
            PAGE_W - MARGIN_R - 64.0,
            PAGE_H - 40.0,
            &format!("Page {page_num}"),
            (1.0, 1.0, 1.0),
        );
        (c, PAGE_H - 68.0)
    };

    let draw_table_header = |c: &mut Content, top_y: f32| -> f32 {
        let h = 20.0;
        draw_rect(c, (MARGIN_L, top_y - h, CONTENT_W, h), (0.10, 0.25, 0.42));
        let mut x = MARGIN_L + 4.0;
        for (i, title) in col_titles.iter().enumerate() {
            draw_text(c, "F2", 8.0, x, top_y - 13.5, title, (1.0, 1.0, 1.0));
            x += col_widths[i];
        }
        top_y - h
    };

    let (mut cur, mut cur_y) = start_page(1);

    // Executive KPI Strip on Page 1
    let kpi_h = 40.0;
    let kpi_gap = 8.0;
    let kpi_w = (CONTENT_W - 3.0 * kpi_gap) / 4.0;
    let kpis = [
        ("TOTAL MEMBERS", format!("{total_members}"), format!("{} societies", society_stats.len())),
        ("TOTAL MILK POURED", format!("{total_milk:.2} L"), "Consolidated procurement".to_string()),
        (
            "MILCH ANIMALS (IM / DRY)",
            format!("{total_in_milk} / {total_dry}"),
            format!("{} total herd", total_in_milk + total_dry),
        ),
        (
            "SERVICE ALLOCATIONS",
            format!("{total_svcs}"),
            if total_members > 0 {
                format!("{:.1} avg / member", total_svcs as f64 / total_members as f64)
            } else {
                "0.0 avg / member".to_string()
            },
        ),
    ];
    for (idx, (label, val, sub)) in kpis.iter().enumerate() {
        let kx = MARGIN_L + idx as f32 * (kpi_w + kpi_gap);
        draw_rect(&mut cur, (kx, cur_y - kpi_h, kpi_w, kpi_h), (0.95, 0.97, 0.99));
        draw_text(&mut cur, "F2", 7.0, kx + 8.0, cur_y - 12.0, label, (0.35, 0.43, 0.52));
        draw_text(&mut cur, "F2", 12.0, kx + 8.0, cur_y - 26.0, val, (0.08, 0.14, 0.22));
        draw_text(&mut cur, "F1", 7.0, kx + 8.0, cur_y - 36.0, sub, (0.42, 0.50, 0.58));
    }
    cur_y -= kpi_h + 12.0;

    // Optional Society Breakdown Table on Page 1 (up to 6 lines compact)
    if !society_stats.is_empty() {
        draw_text(
            &mut cur,
            "F2",
            9.5,
            MARGIN_L,
            cur_y - 10.0,
            "Milk Society Summary",
            (0.08, 0.14, 0.22),
        );
        cur_y -= 16.0;
        draw_rect(&mut cur, (MARGIN_L, cur_y - 16.0, CONTENT_W, 16.0), (0.90, 0.94, 0.98));
        let sw = [320.0, 90.0, 120.0, 90.0, 80.0, 86.0];
        let stitles = ["Milk Society", "Members", "Milk Poured (L)", "In Milk", "Dry", "Services"];
        let mut sx = MARGIN_L + 4.0;
        for (i, t) in stitles.iter().enumerate() {
            draw_text(&mut cur, "F2", 7.5, sx, cur_y - 11.0, t, (0.12, 0.22, 0.34));
            sx += sw[i];
        }
        cur_y -= 16.0;

        for (r_idx, (_, (label, cnt, milk, im, dry, svcs))) in society_stats.iter().enumerate() {
            if cur_y < 140.0 {
                break;
            }
            if r_idx % 2 == 1 {
                draw_rect(&mut cur, (MARGIN_L, cur_y - 14.0, CONTENT_W, 14.0), (0.97, 0.98, 1.0));
            }
            let vals = [
                truncate_chars(&sanitize_pdf_text(label), 54),
                cnt.to_string(),
                format!("{milk:.2}"),
                im.to_string(),
                dry.to_string(),
                svcs.to_string(),
            ];
            let mut sx = MARGIN_L + 4.0;
            for (i, v) in vals.iter().enumerate() {
                draw_text(&mut cur, "F1", 7.5, sx, cur_y - 10.0, v, (0.15, 0.20, 0.28));
                sx += sw[i];
            }
            cur_y -= 14.0;
        }
        cur_y -= 12.0;
    }

    draw_text(
        &mut cur,
        "F2",
        9.5,
        MARGIN_L,
        cur_y - 10.0,
        "Producer Register Details",
        (0.08, 0.14, 0.22),
    );
    cur_y -= 16.0;
    cur_y = draw_table_header(&mut cur, cur_y);
    y = cur_y;

    let mut page_num = 1_usize;

    if records.is_empty() {
        draw_text(
            &mut cur,
            "F1",
            9.0,
            MARGIN_L + 8.0,
            y - 18.0,
            "No producer records matched the current scope/filters.",
            (0.4, 0.45, 0.5),
        );
    }

    for (idx, r) in records.iter().enumerate() {
        let svcs_text = summarize_services(r, custom_schemes);
        let wrapped_svcs = wrap_text(&sanitize_pdf_text(&svcs_text), 58, 3);
        let row_h = (wrapped_svcs.len().max(1) as f32) * 10.5 + 8.0;

        if y - row_h < 38.0 {
            draw_text(
                &mut cur,
                "F1",
                7.5,
                MARGIN_L,
                18.0,
                "Madurai District Co-operative Milk Producers' Union | Aavin Membadu Export",
                (0.45, 0.50, 0.58),
            );
            page_contents.push(cur);
            page_num += 1;
            let (next_c, next_y) = start_page(page_num);
            cur = next_c;
            y = draw_table_header(&mut cur, next_y);
        }

        if idx % 2 == 1 {
            draw_rect(&mut cur, (MARGIN_L, y - row_h, CONTENT_W, row_h), (0.965, 0.978, 0.992));
        }

        let society_display = if !r.society_name.is_empty() {
            truncate_chars(&sanitize_pdf_text(&r.society_name), 22)
        } else {
            truncate_chars(&r.village_id, 22)
        };

        let base_cells = [
            r.sl_no.to_string(),
            truncate_chars(&r.member_number, 13),
            truncate_chars(&sanitize_pdf_text(&r.member_name), 22),
            society_display,
            format!("{:.2}", r.milk_quantity_liters),
            format!("{}/{}", r.milch_animals_in_milk, r.milch_animals_dry),
            r.services_count.to_string(),
        ];

        let mut x = MARGIN_L + 4.0;
        for (c_idx, val) in base_cells.iter().enumerate() {
            draw_text(&mut cur, "F1", 7.8, x, y - 12.0, val, (0.10, 0.14, 0.20));
            x += col_widths[c_idx];
        }

        for (line_idx, line) in wrapped_svcs.iter().enumerate() {
            draw_text(
                &mut cur,
                "F1",
                7.5,
                x,
                y - 11.5 - (line_idx as f32 * 10.0),
                line,
                (0.18, 0.24, 0.32),
            );
        }

        y -= row_h;
    }

    draw_text(
        &mut cur,
        "F1",
        7.5,
        MARGIN_L,
        18.0,
        "Madurai District Co-operative Milk Producers' Union | Aavin Membadu Export",
        (0.45, 0.50, 0.58),
    );
    page_contents.push(cur);

    // Assemble PDF document with pdf-writer
    let mut pdf = Pdf::new();
    let catalog_id = Ref::new(1);
    let pages_id = Ref::new(2);
    let font_regular_id = Ref::new(3);
    let font_bold_id = Ref::new(4);

    pdf.catalog(catalog_id).pages(pages_id);

    pdf.type1_font(font_regular_id)
        .base_font(Name(b"Helvetica"));
    pdf.type1_font(font_bold_id)
        .base_font(Name(b"Helvetica-Bold"));

    let mut page_ids = Vec::with_capacity(page_contents.len());
    let mut next_id = 5_i32;

    for content in page_contents {
        let page_id = Ref::new(next_id);
        let content_id = Ref::new(next_id + 1);
        next_id += 2;
        page_ids.push(page_id);

        let mut page = pdf.page(page_id);
        page.parent(pages_id);
        page.media_box(Rect::new(0.0, 0.0, PAGE_W, PAGE_H));
        page.contents(content_id);
        let mut resources = page.resources();
        let mut fonts = resources.fonts();
        fonts.pair(Name(b"F1"), font_regular_id);
        fonts.pair(Name(b"F2"), font_bold_id);
        fonts.finish();
        resources.finish();
        page.finish();

        let bytes = content.finish();
        pdf.stream(content_id, &bytes);
    }

    let mut pages = pdf.pages(pages_id);
    pages.count(page_ids.len() as i32);
    pages.kids(page_ids);
    pages.finish();

    pdf.finish()
}
