use crate::{AppData, Invoice, InvoiceKind, InvoiceStatus, InvoiceUnit, PostalAddress};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ElectronicReadiness {
    pub blocking: Vec<String>,
    pub warnings: Vec<String>,
}

impl ElectronicReadiness {
    pub fn ready(&self) -> bool {
        self.blocking.is_empty()
    }
}

fn valid_siren(value: &str) -> bool {
    value.len() == 9 && value.bytes().all(|byte| byte.is_ascii_digit())
}

fn complete_address(address: &PostalAddress) -> bool {
    !address.line1.trim().is_empty()
        && !address.postal_code.trim().is_empty()
        && !address.city.trim().is_empty()
        && address.country_code.trim().len() == 2
}

pub fn electronic_readiness(invoice: &Invoice, _data: &AppData) -> ElectronicReadiness {
    let mut report = ElectronicReadiness::default();
    if invoice.status == InvoiceStatus::Draft || !invoice.is_locked() {
        report
            .blocking
            .push("Le document doit d’abord être émis et verrouillé.".into());
    }
    if !valid_siren(&invoice.issuer.siren) {
        report
            .blocking
            .push("Le SIREN émetteur doit contenir exactement 9 chiffres.".into());
    }
    if !valid_siren(&invoice.customer.siren) {
        report
            .blocking
            .push("Le SIREN du client doit contenir exactement 9 chiffres.".into());
    }
    if !complete_address(&invoice.issuer.address) {
        report
            .blocking
            .push("L’adresse complète de l’émetteur est requise.".into());
    }
    if !complete_address(&invoice.customer.address) {
        report
            .blocking
            .push("L’adresse complète de facturation du client est requise.".into());
    }
    if invoice.operation_category.trim().is_empty() {
        report
            .blocking
            .push("La catégorie de l’opération doit être renseignée.".into());
    }
    if invoice.items.is_empty()
        || invoice
            .items
            .iter()
            .any(|item| item.description.trim().is_empty() || item.quantity <= 0.0)
    {
        report
            .blocking
            .push("Chaque ligne doit être structurée et avoir une quantité positive.".into());
    }
    if invoice.issuer.address.country_code != "FR" || invoice.customer.address.country_code != "FR"
    {
        report.warnings.push(
            "L’opération n’est pas un B2B domestique France standard : vérifier le e-reporting avec la plateforme agréée."
                .into(),
        );
    }
    if invoice.kind == InvoiceKind::CreditNote && invoice.source_invoice_id.is_none() {
        report
            .blocking
            .push("Un avoir électronique doit référencer la facture corrigée.".into());
    }
    report.warnings.push(
        "Export préparatoire UBL 2.1 : validation et transmission obligatoires via une plateforme agréée."
            .into(),
    );
    report
}

fn xml(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn amount(cents: i64, credit: bool) -> String {
    let value = if credit { cents.abs() } else { cents };
    format!("{:.2}", value as f64 / 100.0)
}

fn quantity(value: f64) -> String {
    let mut rendered = format!("{value:.4}");
    while rendered.ends_with('0') {
        rendered.pop();
    }
    if rendered.ends_with('.') {
        rendered.push('0');
    }
    rendered
}

fn unit_code(unit: InvoiceUnit) -> &'static str {
    match unit {
        InvoiceUnit::Day => "DAY",
        InvoiceUnit::Hour => "HUR",
        InvoiceUnit::Item => "C62",
    }
}

fn address_with_tag_xml(address: &PostalAddress, tag: &str) -> String {
    format!(
        "<cac:{tag}><cbc:StreetName>{}</cbc:StreetName><cbc:AdditionalStreetName>{}</cbc:AdditionalStreetName><cbc:CityName>{}</cbc:CityName><cbc:PostalZone>{}</cbc:PostalZone><cac:Country><cbc:IdentificationCode>{}</cbc:IdentificationCode></cac:Country></cac:{tag}>",
        xml(&address.line1),
        xml(&address.line2),
        xml(&address.city),
        xml(&address.postal_code),
        xml(&address.country_code.to_uppercase()),
    )
}

fn address_xml(address: &PostalAddress) -> String {
    address_with_tag_xml(address, "PostalAddress")
}

fn party_xml(role: &str, party: &crate::PartySnapshot) -> String {
    format!(
        "<cac:{role}><cac:Party><cbc:EndpointID schemeID=\"0002\">{siren}</cbc:EndpointID><cac:PartyIdentification><cbc:ID schemeID=\"0002\">{siren}</cbc:ID></cac:PartyIdentification><cac:PartyName><cbc:Name>{name}</cbc:Name></cac:PartyName>{address}<cac:PartyTaxScheme><cbc:CompanyID>{vat}</cbc:CompanyID><cac:TaxScheme><cbc:ID>VAT</cbc:ID></cac:TaxScheme></cac:PartyTaxScheme><cac:PartyLegalEntity><cbc:RegistrationName>{name}</cbc:RegistrationName><cbc:CompanyID>{siren}</cbc:CompanyID></cac:PartyLegalEntity></cac:Party></cac:{role}>",
        siren = xml(&party.siren),
        name = xml(&party.legal_name),
        address = address_xml(&party.address),
        vat = xml(&party.vat_number),
    )
}

pub fn build_ubl_xml(invoice: &Invoice, data: &AppData) -> Result<Vec<u8>, String> {
    let readiness = electronic_readiness(invoice, data);
    if !readiness.ready() {
        return Err(readiness.blocking.join(" "));
    }
    let credit = invoice.kind == InvoiceKind::CreditNote;
    let (root, type_tag, type_code, line_tag, quantity_tag) = if credit {
        (
            "CreditNote",
            "CreditNoteTypeCode",
            "381",
            "CreditNoteLine",
            "CreditedQuantity",
        )
    } else {
        (
            "Invoice",
            "InvoiceTypeCode",
            if invoice.kind == InvoiceKind::Corrective {
                "384"
            } else {
                "380"
            },
            "InvoiceLine",
            "InvoicedQuantity",
        )
    };
    let namespace = if credit {
        "urn:oasis:names:specification:ubl:schema:xsd:CreditNote-2"
    } else {
        "urn:oasis:names:specification:ubl:schema:xsd:Invoice-2"
    };
    let currency = xml(&invoice.currency);
    let mut output = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><{root} xmlns=\"{namespace}\" xmlns:cac=\"urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2\" xmlns:cbc=\"urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2\"><cbc:UBLVersionID>2.1</cbc:UBLVersionID><cbc:CustomizationID>urn:cen.eu:en16931:2017</cbc:CustomizationID><cbc:ID>{id}</cbc:ID><cbc:IssueDate>{issue}</cbc:IssueDate><cbc:DueDate>{due}</cbc:DueDate><cbc:{type_tag}>{type_code}</cbc:{type_tag}><cbc:Note>Catégorie d’opération : {category}</cbc:Note><cbc:Note>TVA sur les débits : {vat_debits}</cbc:Note><cbc:DocumentCurrencyCode>{currency}</cbc:DocumentCurrencyCode><cac:InvoicePeriod><cbc:StartDate>{start}</cbc:StartDate><cbc:EndDate>{end}</cbc:EndDate></cac:InvoicePeriod>",
        id = xml(&invoice.number),
        issue = invoice.issue_date,
        due = invoice.due_date,
        category = xml(&invoice.operation_category),
        vat_debits = if invoice.vat_on_debits { "oui" } else { "non" },
        start = invoice.period_start,
        end = invoice.period_end,
    );
    if let Some(source_id) = invoice.source_invoice_id
        && let Some(source) = data.invoice(source_id)
    {
        output.push_str(&format!("<cac:BillingReference><cac:InvoiceDocumentReference><cbc:ID>{}</cbc:ID><cbc:IssueDate>{}</cbc:IssueDate></cac:InvoiceDocumentReference></cac:BillingReference>", xml(&source.number), source.issue_date));
    }
    output.push_str(&party_xml("AccountingSupplierParty", &invoice.issuer));
    output.push_str(&party_xml("AccountingCustomerParty", &invoice.customer));
    if let Some(delivery) = &invoice.delivery_address
        && delivery != &invoice.customer.address
    {
        output.push_str(&format!(
            "<cac:Delivery>{}</cac:Delivery>",
            address_with_tag_xml(delivery, "DeliveryAddress")
        ));
    }
    if !invoice.issuer.iban.trim().is_empty() {
        output.push_str(&format!("<cac:PaymentMeans><cbc:PaymentMeansCode>30</cbc:PaymentMeansCode><cac:PayeeFinancialAccount><cbc:ID>{}</cbc:ID></cac:PayeeFinancialAccount></cac:PaymentMeans>", xml(&invoice.issuer.iban)));
    }
    output.push_str(&format!(
        "<cac:PaymentTerms><cbc:Note>{}</cbc:Note></cac:PaymentTerms>",
        xml(&invoice.terms.payment_terms_text)
    ));
    output.push_str(&format!(
        "<cac:TaxTotal><cbc:TaxAmount currencyID=\"{currency}\">{}</cbc:TaxAmount>",
        amount(invoice.tax_cents(), credit)
    ));
    for item in &invoice.items {
        let category = if item.tax_rate_basis_points == 0 {
            "E"
        } else {
            "S"
        };
        let exemption = if item.tax_rate_basis_points == 0 {
            format!(
                "<cbc:TaxExemptionReason>{}</cbc:TaxExemptionReason>",
                xml(&item.tax_exemption)
            )
        } else {
            String::new()
        };
        output.push_str(&format!("<cac:TaxSubtotal><cbc:TaxableAmount currencyID=\"{currency}\">{}</cbc:TaxableAmount><cbc:TaxAmount currencyID=\"{currency}\">{}</cbc:TaxAmount><cac:TaxCategory><cbc:ID>{category}</cbc:ID><cbc:Percent>{:.2}</cbc:Percent>{exemption}<cac:TaxScheme><cbc:ID>VAT</cbc:ID></cac:TaxScheme></cac:TaxCategory></cac:TaxSubtotal>", amount(item.subtotal_cents(), credit), amount(item.tax_cents(), credit), item.tax_rate_basis_points as f64 / 100.0));
    }
    output.push_str("</cac:TaxTotal>");
    output.push_str(&format!("<cac:LegalMonetaryTotal><cbc:LineExtensionAmount currencyID=\"{currency}\">{}</cbc:LineExtensionAmount><cbc:TaxExclusiveAmount currencyID=\"{currency}\">{}</cbc:TaxExclusiveAmount><cbc:TaxInclusiveAmount currencyID=\"{currency}\">{}</cbc:TaxInclusiveAmount><cbc:PayableAmount currencyID=\"{currency}\">{}</cbc:PayableAmount></cac:LegalMonetaryTotal>", amount(invoice.subtotal_cents(), credit), amount(invoice.subtotal_cents(), credit), amount(invoice.total_cents(), credit), amount(invoice.total_cents(), credit)));
    for (index, item) in invoice.items.iter().enumerate() {
        output.push_str(&format!("<cac:{line_tag}><cbc:ID>{}</cbc:ID><cbc:{quantity_tag} unitCode=\"{}\">{}</cbc:{quantity_tag}><cbc:LineExtensionAmount currencyID=\"{currency}\">{}</cbc:LineExtensionAmount><cac:Item><cbc:Name>{}</cbc:Name><cac:ClassifiedTaxCategory><cbc:ID>{}</cbc:ID><cbc:Percent>{:.2}</cbc:Percent><cac:TaxScheme><cbc:ID>VAT</cbc:ID></cac:TaxScheme></cac:ClassifiedTaxCategory></cac:Item><cac:Price><cbc:PriceAmount currencyID=\"{currency}\">{}</cbc:PriceAmount></cac:Price></cac:{line_tag}>", index + 1, unit_code(item.unit), quantity(item.quantity), amount(item.subtotal_cents(), credit), xml(&item.description), if item.tax_rate_basis_points == 0 { "E" } else { "S" }, item.tax_rate_basis_points as f64 / 100.0, amount(item.unit_price_cents, credit)));
    }
    output.push_str(&format!("</{root}>"));
    Ok(output.into_bytes())
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;

    use super::*;

    fn ready_invoice() -> (AppData, crate::Invoice) {
        let mut data = AppData::demo();
        data.profile.address.line1 = "1 rue Émetteur".into();
        data.profile.address.postal_code = "75001".into();
        data.profile.address.city = "Paris".into();
        data.profile.siren = "123456789".into();
        data.clients[0].address.line1 = "2 avenue Client".into();
        data.clients[0].address.postal_code = "69001".into();
        data.clients[0].address.city = "Lyon".into();
        let mut invoice = data.invoices[1].clone();
        invoice.issuer = data.profile.party_snapshot();
        invoice.customer = data.clients[0].party_snapshot();
        invoice.issue_date = NaiveDate::from_ymd_opt(2026, 8, 28).unwrap();
        invoice.locked_at = Some("2026-08-28T00:00:00Z".into());
        (data, invoice)
    }

    #[test]
    fn readiness_rejects_a_draft_and_missing_siren() {
        let data = AppData::empty();
        let invoice = AppData::demo().invoices[0].clone();
        let report = electronic_readiness(&invoice, &data);
        assert!(!report.ready());
        assert!(report.blocking.iter().any(|issue| issue.contains("SIREN")));
    }

    #[test]
    fn exports_structured_ubl_with_required_identifiers() {
        let (data, invoice) = ready_invoice();
        let bytes = build_ubl_xml(&invoice, &data).expect("build UBL");
        let xml = String::from_utf8(bytes).unwrap();
        assert!(xml.starts_with("<?xml version=\"1.0\""));
        assert!(xml.contains("<cbc:UBLVersionID>2.1</cbc:UBLVersionID>"));
        assert!(xml.contains("<cbc:InvoiceTypeCode>380</cbc:InvoiceTypeCode>"));
        assert!(xml.contains("schemeID=\"0002\">123456789"));
        assert!(xml.contains("1 rue Émetteur"));
    }

    #[test]
    fn exports_credit_note_with_a_reference_and_positive_ubl_amounts() {
        let (mut data, invoice) = ready_invoice();
        let source = data
            .invoices
            .iter_mut()
            .find(|candidate| candidate.id == invoice.id)
            .expect("source invoice");
        *source = invoice.clone();
        let id = data
            .create_credit_note_draft(
                invoice.id,
                "Correction",
                NaiveDate::from_ymd_opt(2026, 8, 29).unwrap(),
            )
            .unwrap();
        let mut credit = data.invoice(id).unwrap().clone();
        credit.status = InvoiceStatus::Issued;
        credit.locked_at = Some("2026-08-29T00:00:00Z".into());
        let xml = String::from_utf8(build_ubl_xml(&credit, &data).unwrap()).unwrap();
        assert!(xml.contains("<CreditNote "));
        assert!(xml.contains("<cbc:CreditNoteTypeCode>381</cbc:CreditNoteTypeCode>"));
        assert!(xml.contains(&format!("<cbc:ID>{}</cbc:ID>", invoice.number)));
        assert!(!xml.contains(">-6000.00<"));
    }
}
