use std::collections::{BTreeMap, BTreeSet};

use chrono::{Datelike, Duration, NaiveDate};

use crate::{AppData, BillingUnit, Invoice, InvoiceTemplate, ReportGrouping, format_money};

#[derive(Debug, Clone, PartialEq)]
pub struct ReportRow {
    pub period: String,
    pub client: String,
    pub description: String,
    pub quantity: f64,
    pub unit: BillingUnit,
    pub rate_cents: i64,
    pub amount_cents: i64,
    pub currency: String,
    pub note: String,
}

pub fn build_report_rows(
    data: &AppData,
    year: i32,
    month: u32,
    grouping: ReportGrouping,
) -> Vec<ReportRow> {
    let (start, end) = AppData::month_bounds(year, month);
    match grouping {
        ReportGrouping::Daily => {
            let mut rows = data
                .activities
                .iter()
                .filter(|entry| entry.date >= start && entry.date <= end)
                .map(|entry| ReportRow {
                    period: entry.date.format("%d/%m/%Y").to_string(),
                    client: data
                        .client(entry.client_id)
                        .map(|client| client.company_name.clone())
                        .unwrap_or_else(|| "Client supprimé".into()),
                    description: if entry.note.trim().is_empty() {
                        "Prestation".into()
                    } else {
                        entry.note.clone()
                    },
                    quantity: entry.quantity,
                    unit: entry.unit,
                    rate_cents: entry.rate_cents,
                    amount_cents: entry.amount_cents(),
                    currency: entry.currency.clone(),
                    note: entry.note.clone(),
                })
                .collect::<Vec<_>>();
            rows.sort_by(|left, right| {
                left.period
                    .cmp(&right.period)
                    .then_with(|| left.client.cmp(&right.client))
            });
            rows
        }
        ReportGrouping::Weekly => {
            type Key = (i32, u32, String, BillingUnit, i64, String);
            let mut groups = BTreeMap::<Key, (f64, i64, BTreeSet<String>)>::new();
            for entry in data
                .activities
                .iter()
                .filter(|entry| entry.date >= start && entry.date <= end)
            {
                let iso = entry.date.iso_week();
                let client = data
                    .client(entry.client_id)
                    .map(|client| client.company_name.clone())
                    .unwrap_or_else(|| "Client supprimé".into());
                let values = groups
                    .entry((
                        iso.year(),
                        iso.week(),
                        client,
                        entry.unit,
                        entry.rate_cents,
                        entry.currency.clone(),
                    ))
                    .or_default();
                values.0 += entry.quantity;
                values.1 += entry.amount_cents();
                if !entry.note.trim().is_empty() {
                    values.2.insert(entry.note.trim().to_string());
                }
            }
            groups
                .into_iter()
                .map(
                    |(
                        (iso_year, week, client, unit, rate, currency),
                        (quantity, amount, notes),
                    )| {
                        let monday =
                            NaiveDate::from_isoywd_opt(iso_year, week, chrono::Weekday::Mon)
                                .expect("valid ISO week");
                        let sunday = monday + Duration::days(6);
                        ReportRow {
                            period: format!(
                                "S{week:02} · {}–{}",
                                monday.format("%d/%m"),
                                sunday.format("%d/%m/%Y")
                            ),
                            client,
                            description: if notes.is_empty() {
                                "Prestations".into()
                            } else {
                                notes.iter().cloned().collect::<Vec<_>>().join(" · ")
                            },
                            quantity,
                            unit,
                            rate_cents: rate,
                            amount_cents: amount,
                            currency,
                            note: notes.into_iter().collect::<Vec<_>>().join(" | "),
                        }
                    },
                )
                .collect()
        }
    }
}

fn csv_escape(value: &str) -> String {
    format!("\"{}\"", value.replace('"', "\"\""))
}

pub fn build_cra_csv(data: &AppData, year: i32, month: u32, grouping: ReportGrouping) -> Vec<u8> {
    let mut csv = String::from(
        "\u{feff}Période;Client;Description;Quantité;Unité;Tarif HT;Montant HT;Devise;Notes\r\n",
    );
    for row in build_report_rows(data, year, month, grouping) {
        let fields = [
            row.period,
            row.client,
            row.description,
            format!("{:.2}", row.quantity).replace('.', ","),
            row.unit.label().into(),
            format!("{:.2}", row.rate_cents as f64 / 100.0).replace('.', ","),
            format!("{:.2}", row.amount_cents as f64 / 100.0).replace('.', ","),
            row.currency,
            row.note,
        ];
        csv.push_str(
            &fields
                .iter()
                .map(|value| csv_escape(value))
                .collect::<Vec<_>>()
                .join(";"),
        );
        csv.push_str("\r\n");
    }
    csv.into_bytes()
}

#[derive(Debug, Clone)]
struct PdfText {
    value: String,
    bold: bool,
    size: u8,
}

impl PdfText {
    fn normal(value: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            bold: false,
            size: 10,
        }
    }

    fn bold(value: impl Into<String>, size: u8) -> Self {
        Self {
            value: value.into(),
            bold: true,
            size,
        }
    }
}

fn win_ansi_byte(character: char) -> u8 {
    match character {
        '\u{20ac}' => 0x80,
        '\u{201a}' => 0x82,
        '\u{0192}' => 0x83,
        '\u{201e}' => 0x84,
        '\u{2026}' => 0x85,
        '\u{2020}' => 0x86,
        '\u{2021}' => 0x87,
        '\u{02c6}' => 0x88,
        '\u{2030}' => 0x89,
        '\u{0160}' => 0x8a,
        '\u{2039}' => 0x8b,
        '\u{0152}' => 0x8c,
        '\u{017d}' => 0x8e,
        '\u{2018}' => 0x91,
        '\u{2019}' => 0x92,
        '\u{201c}' => 0x93,
        '\u{201d}' => 0x94,
        '\u{2022}' => 0x95,
        '\u{2013}' => 0x96,
        '\u{2014}' => 0x97,
        '\u{02dc}' => 0x98,
        '\u{2122}' => 0x99,
        '\u{0161}' => 0x9a,
        '\u{203a}' => 0x9b,
        '\u{0153}' => 0x9c,
        '\u{017e}' => 0x9e,
        '\u{0178}' => 0x9f,
        value if (value as u32) <= 0xff => value as u8,
        _ => b'?',
    }
}

fn pdf_safe_bytes(value: &str) -> Vec<u8> {
    let mut result = Vec::with_capacity(value.len());
    for character in value.chars() {
        let byte = win_ansi_byte(if matches!(character, '\r' | '\n') {
            ' '
        } else {
            character
        });
        if matches!(byte, b'\\' | b'(' | b')') {
            result.push(b'\\');
        }
        result.push(byte);
    }
    result
}

fn push_pdf_text(stream: &mut Vec<u8>, value: &str) {
    stream.push(b'(');
    stream.extend_from_slice(&pdf_safe_bytes(value));
    stream.extend_from_slice(b") Tj\n");
}

fn paginate(
    lines: Vec<PdfText>,
    first_page_limit: usize,
    other_page_limit: usize,
) -> Vec<Vec<PdfText>> {
    let mut pages = Vec::new();
    let mut remaining = lines.as_slice();
    let mut limit = first_page_limit;
    while !remaining.is_empty() {
        let take = remaining.len().min(limit);
        pages.push(remaining[..take].to_vec());
        remaining = &remaining[take..];
        limit = other_page_limit;
    }
    if pages.is_empty() {
        pages.push(vec![PdfText::normal("Aucune donnée")]);
    }
    pages
}

fn create_pdf(pages: Vec<Vec<PdfText>>, title: &str) -> Vec<u8> {
    let page_count = pages.len();
    let pages_object = 2_usize;
    let regular_font = 3_usize;
    let bold_font = 4_usize;
    let mut objects = vec![Vec::<u8>::new(); 4 + page_count * 2];
    objects[0] = b"<< /Type /Catalog /Pages 2 0 R >>".to_vec();
    let kids = (0..page_count)
        .map(|index| format!("{} 0 R", 5 + index * 2))
        .collect::<Vec<_>>()
        .join(" ");
    objects[pages_object - 1] =
        format!("<< /Type /Pages /Kids [{kids}] /Count {page_count} >>").into_bytes();
    objects[regular_font - 1] =
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
            .to_vec();
    objects[bold_font - 1] =
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>"
            .to_vec();

    for (index, page_lines) in pages.into_iter().enumerate() {
        let page_object = 5 + index * 2;
        let content_object = page_object + 1;
        objects[page_object - 1] = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> /Contents {content_object} 0 R >>"
        )
        .into_bytes();
        let mut stream = b"BT\n/F2 9 Tf\n46 816 Td\n".to_vec();
        push_pdf_text(&mut stream, title);
        stream.extend_from_slice(b"0 -24 Td\n");
        for line in page_lines {
            let font = if line.bold { "F2" } else { "F1" };
            stream.extend_from_slice(format!("/{font} {} Tf\n", line.size).as_bytes());
            push_pdf_text(&mut stream, &line.value);
            stream.extend_from_slice(
                format!("0 -{} Td\n", if line.size >= 16 { 24 } else { 15 }).as_bytes(),
            );
        }
        stream.extend_from_slice(b"ET\n");
        let mut content = format!("<< /Length {} >>\nstream\n", stream.len()).into_bytes();
        content.extend_from_slice(&stream);
        content.extend_from_slice(b"endstream");
        objects[content_object - 1] = content;
    }

    let mut pdf = Vec::new();
    pdf.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");
    let mut offsets = vec![0_usize];
    for (index, object) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n", index + 1).as_bytes());
        pdf.extend_from_slice(object);
        pdf.extend_from_slice(b"\nendobj\n");
    }
    let xref = pdf.len();
    pdf.extend_from_slice(format!("xref\n0 {}\n", objects.len() + 1).as_bytes());
    pdf.extend_from_slice(b"0000000000 65535 f \n");
    for offset in offsets.into_iter().skip(1) {
        pdf.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    pdf
}

pub fn build_cra_pdf(data: &AppData, year: i32, month: u32, grouping: ReportGrouping) -> Vec<u8> {
    let rows = build_report_rows(data, year, month, grouping);
    let mut lines = vec![
        PdfText::bold(format!("Compte rendu d'activité · {month:02}/{year}"), 18),
        PdfText::normal(format!("Regroupement : {}", grouping.label())),
        PdfText::normal("Période | Client | Quantité | Tarif | Montant HT"),
    ];
    let mut totals = BTreeMap::<String, i64>::new();
    for row in rows {
        *totals.entry(row.currency.clone()).or_default() += row.amount_cents;
        lines.push(PdfText::normal(format!(
            "{} | {} | {:.2} {} | {} | {}",
            row.period,
            row.client,
            row.quantity,
            row.unit.short_label(),
            format_money(row.rate_cents, &row.currency),
            format_money(row.amount_cents, &row.currency)
        )));
        if !row.description.trim().is_empty() {
            lines.push(PdfText::normal(format!("  {}", row.description)));
        }
    }
    lines.push(PdfText::bold("Totaux par devise", 12));
    for (currency, amount) in totals {
        lines.push(PdfText::bold(format_money(amount, &currency), 11));
    }
    create_pdf(paginate(lines, 44, 48), "Simple Free · CRA")
}

pub fn build_invoice_pdf(invoice: &Invoice, data: &AppData) -> Vec<u8> {
    let terms = if invoice.terms.is_empty() {
        data.profile.legal_terms_snapshot()
    } else {
        invoice.terms.clone()
    };
    let mut lines = vec![
        PdfText::bold(
            format!("{} {}", invoice.kind.label().to_uppercase(), invoice.number),
            20,
        ),
        PdfText::normal(format!(
            "Émise le {} · Échéance {}",
            invoice.issue_date.format("%d/%m/%Y"),
            invoice.due_date.format("%d/%m/%Y")
        )),
        PdfText::normal(format!(
            "Prestation du {} · {}",
            invoice.service_date.format("%d/%m/%Y"),
            invoice.operation_category
        )),
        PdfText::bold("Émetteur", 12),
        PdfText::normal(format!(
            "{} {}",
            invoice.issuer.legal_name, invoice.issuer.legal_form
        )),
        PdfText::normal(invoice.issuer.address.compact()),
        PdfText::normal(format!(
            "SIREN {} · SIRET {} · TVA {}",
            invoice.issuer.siren, invoice.issuer.siret, invoice.issuer.vat_number
        )),
        PdfText::bold("Client", 12),
        PdfText::normal(invoice.customer.legal_name.clone()),
        PdfText::normal(invoice.customer.address.compact()),
        PdfText::normal(format!(
            "SIREN {} · TVA {}",
            invoice.customer.siren, invoice.customer.vat_number
        )),
        PdfText::bold("Prestations", 12),
        PdfText::normal("Description | Quantité | Unité | Prix HT | TVA | Total HT"),
    ];
    for item in &invoice.items {
        lines.push(PdfText::normal(format!(
            "{} | {:.2} | {} | {} | {:.2}% | {}",
            item.description,
            item.quantity,
            item.unit.label(),
            format_money(item.unit_price_cents, &invoice.currency),
            item.tax_rate_basis_points as f64 / 100.0,
            format_money(item.subtotal_cents(), &invoice.currency)
        )));
        if item.tax_rate_basis_points == 0 && !item.tax_exemption.trim().is_empty() {
            lines.push(PdfText::normal(format!(
                "  Exonération : {}",
                item.tax_exemption
            )));
        }
    }
    lines.extend([
        PdfText::bold(
            format!(
                "Total HT : {}",
                format_money(invoice.subtotal_cents(), &invoice.currency)
            ),
            12,
        ),
        PdfText::bold(
            format!(
                "TVA : {}",
                format_money(invoice.tax_cents(), &invoice.currency)
            ),
            12,
        ),
        PdfText::bold(
            format!(
                "Total TTC : {}",
                format_money(invoice.total_cents(), &invoice.currency)
            ),
            14,
        ),
        PdfText::normal(format!("Référence : {}", invoice.purchase_order)),
        PdfText::normal(terms.payment_terms_text.clone()),
        PdfText::normal(terms.early_payment_discount.clone()),
        PdfText::normal(terms.late_penalty_text.clone()),
        PdfText::normal(format!(
            "Indemnité forfaitaire de recouvrement : {}",
            format_money(terms.recovery_indemnity_cents, "EUR")
        )),
        PdfText::normal(format!(
            "IBAN {} · BIC/SWIFT {}",
            invoice.issuer.iban, invoice.issuer.bic_swift
        )),
        PdfText::normal(invoice.note.clone()),
    ]);
    if let Some(source_id) = invoice.source_invoice_id {
        let source_number = data
            .invoice(source_id)
            .map(|source| source.number.as_str())
            .unwrap_or("document antérieur");
        lines.push(PdfText::bold(
            format!("Référence au document corrigé : {source_number}"),
            11,
        ));
    }
    if !invoice.correction_reason.trim().is_empty() {
        lines.push(PdfText::normal(format!(
            "Motif de correction : {}",
            invoice.correction_reason
        )));
    }
    if let Some(locked_at) = &invoice.locked_at {
        lines.push(PdfText::normal(format!(
            "Document figé à l’émission : {locked_at}"
        )));
    }
    for field in invoice
        .issuer
        .custom_fields
        .iter()
        .chain(invoice.custom_fields.iter())
    {
        lines.push(PdfText::normal(format!(
            "{} : {}",
            field.label, field.value
        )));
    }
    let title = format!(
        "Simple Free · {} · {}",
        invoice.kind.label(),
        match invoice.template {
            InvoiceTemplate::Classic => "Modèle classique",
            InvoiceTemplate::Modern => "Modèle moderne",
            InvoiceTemplate::Compact => "Modèle compact",
        }
    );
    let limit = if invoice.template == InvoiceTemplate::Compact {
        50
    } else {
        42
    };
    create_pdf(paginate(lines, limit, limit + 4), &title)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ActivityEntry, AppData};
    use uuid::Uuid;

    #[test]
    fn csv_has_bom_separator_and_escaped_multiline_notes() {
        let mut data = AppData::demo();
        data.activities.push(ActivityEntry {
            id: Uuid::new_v4(),
            date: NaiveDate::from_ymd_opt(2026, 8, 21).unwrap(),
            client_id: data.clients[0].id,
            project_id: None,
            quantity: 0.5,
            unit: BillingUnit::Day,
            rate_cents: 50_000,
            currency: "EUR".into(),
            note: "Cadrage; \"produit\"\nSuite".into(),
            invoice_id: None,
        });
        let csv = build_cra_csv(&data, 2026, 8, ReportGrouping::Daily);
        assert!(csv.starts_with(&[0xef, 0xbb, 0xbf]));
        let text = String::from_utf8(csv).unwrap();
        assert!(text.contains(';'));
        assert!(text.contains("\"\"produit\"\""));
    }

    #[test]
    fn weekly_report_groups_matching_activities() {
        let data = AppData::demo();
        let rows = build_report_rows(&data, 2026, 8, ReportGrouping::Weekly);
        assert!(rows.len() < data.activities.len());
        assert!(rows.iter().all(|row| row.period.starts_with('S')));
    }

    #[test]
    fn pdf_exports_are_valid_and_non_empty() {
        let data = AppData::demo();
        let cra = build_cra_pdf(&data, 2026, 8, ReportGrouping::Daily);
        let invoice = build_invoice_pdf(&data.invoices[0], &data);
        assert!(cra.starts_with(b"%PDF-1.4"));
        assert!(invoice.starts_with(b"%PDF-1.4"));
        assert!(cra.len() > 1_000);
        assert!(invoice.len() > 1_000);
        if let Ok(directory) = std::env::var("SIMPLE_FREE_PDF_QA_DIR") {
            std::fs::create_dir_all(&directory).expect("create PDF QA directory");
            std::fs::write(format!("{directory}/cra.pdf"), cra).expect("write CRA PDF");
            std::fs::write(format!("{directory}/invoice.pdf"), invoice).expect("write invoice PDF");
        }
    }

    #[test]
    fn pdf_text_uses_win_ansi_for_french_text_and_euro() {
        assert_eq!(
            pdf_safe_bytes("Échéance € (test)"),
            vec![
                0xc9, b'c', b'h', 0xe9, b'a', b'n', b'c', b'e', b' ', 0x80, b' ', b'\\', b'(',
                b't', b'e', b's', b't', b'\\', b')'
            ]
        );
    }

    #[test]
    fn invoice_pdf_supports_all_templates_and_long_pagination() {
        let data = AppData::demo();
        for template in [
            InvoiceTemplate::Classic,
            InvoiceTemplate::Modern,
            InvoiceTemplate::Compact,
        ] {
            let mut invoice = data.invoices[0].clone();
            invoice.template = template;
            let pdf = build_invoice_pdf(&invoice, &data);
            assert!(pdf.starts_with(b"%PDF-1.4"));
            assert!(
                pdf.windows(b"/Type /Page".len())
                    .any(|part| part == b"/Type /Page")
            );
        }

        let mut invoice = data.invoices[0].clone();
        let source = invoice.items[0].clone();
        invoice.items = (0..90)
            .map(|index| {
                let mut item = source.clone();
                item.id = Uuid::new_v4();
                item.description = format!("Prestation détaillée n°{}", index + 1);
                item
            })
            .collect();
        let pdf = build_invoice_pdf(&invoice, &data);
        let pages = pdf
            .windows(b"/Type /Page ".len())
            .filter(|part| *part == b"/Type /Page ")
            .count();
        assert!(pages >= 2, "expected a paginated PDF, got {pages} page");
    }
}
