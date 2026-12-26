"""Draws the third set of unseen bills (tests/support/unseen.rs, `third`): five with ReportLab and
one, third-chemical.html, with LibreOffice. Everything on them is invented.

    python3 third.py && soffice --headless --convert-to pdf:writer_web_pdf_Export third-chemical.html
"""

from reportlab import rl_config

rl_config.invariant = 1
from reportlab.lib import colors
from reportlab.lib.pagesizes import A4, A5, landscape
from reportlab.lib.styles import ParagraphStyle
from reportlab.lib.units import mm
from reportlab.pdfgen import canvas
from reportlab.platypus import Paragraph, SimpleDocTemplate, Spacer, Table, TableStyle

SMALL = ParagraphStyle("small", fontName="Helvetica", fontSize=8, leading=10)
BODY = ParagraphStyle("body", fontName="Helvetica", fontSize=9, leading=11)
RIGHT = ParagraphStyle("right", parent=BODY, alignment=2)
SERIF = ParagraphStyle("serif", fontName="Times-Roman", fontSize=10, leading=12)


def doc(name, size=A4, margin=15 * mm):
    return SimpleDocTemplate(
        name, pagesize=size, leftMargin=margin, rightMargin=margin, topMargin=margin, bottomMargin=margin
    )


def tiles():
    head = ParagraphStyle("h", fontName="Times-Bold", fontSize=20, leading=24, alignment=1)
    mid = ParagraphStyle("m", parent=SERIF, alignment=1)
    grid = TableStyle(
        [
            ("GRID", (0, 0), (-1, -1), 0.6, colors.black),
            ("FONT", (0, 0), (-1, -1), "Times-Roman", 10),
            ("FONT", (0, 0), (-1, 0), "Times-Bold", 10),
            ("ALIGN", (3, 1), (-1, -1), "RIGHT"),
            ("ALIGN", (0, 0), (-1, 0), "CENTER"),
        ]
    )
    top = Table(
        [
            [
                Paragraph(
                    "<b>Buyer</b><br/>Meena Stores<br/>4, Hill Street, Dharwad 580001<br/>"
                    "Karnataka<br/>GSTIN: 29ZZZZZ2222Z1ZA",
                    SERIF,
                ),
                Paragraph(
                    "Invoice No.: TH/26-27/0394<br/>Date: 11/10/2026<br/>"
                    "Truck No.: RJ00A0000<br/>Place of Supply: Karnataka",
                    SERIF,
                ),
            ]
        ],
        colWidths=[95 * mm, 85 * mm],
        style=[("BOX", (0, 0), (-1, -1), 0.6, colors.black), ("INNERGRID", (0, 0), (-1, -1), 0.6, colors.black)],
    )
    items = Table(
        [
            ["S.N.", "Description", "HSN", "Boxes", "Rate per Box", "Amount (Rs.)"],
            ["1", "Vitrified tile 600 x 600, ivory", "6907", "120", "540.00", "64,800.00"],
            ["2", "Wall tile 300 x 450, blue", "6907", "80", "310.00", "24,800.00"],
            ["", "", "", "", "Total", "89,600.00"],
            ["", "", "", "", "Loading & Cartage", "1,200.00"],
            ["", "", "", "", "Taxable Value", "90,800.00"],
            ["", "", "", "", "IGST 18%", "16,344.00"],
            ["", "", "", "", "Grand Total", "1,07,144.00"],
        ],
        colWidths=[12 * mm, 66 * mm, 16 * mm, 18 * mm, 36 * mm, 32 * mm],
        style=grid,
    )
    doc("third-tiles.pdf").build(
        [
            Paragraph("ARAVALLI TILE HOUSE", head),
            Paragraph("Sanganer Bazar, Jaipur 302029, Rajasthan", mid),
            Paragraph("GSTIN: 08ZZZZZ1111Z1ZK", mid),
            Spacer(1, 4 * mm),
            top,
            Spacer(1, 3 * mm),
            items,
            Spacer(1, 6 * mm),
            Paragraph("Rupees One Lakh Seven Thousand One Hundred Forty Four Only", SERIF),
            Spacer(1, 10 * mm),
            Paragraph("For Aravalli Tile House", ParagraphStyle("r", parent=SERIF, alignment=2)),
        ]
    )


def office():
    c = [
        ["Item", "HSN/SAC", "Qty", "Unit", "Rate", "Disc %", "Taxable", "CGST", "", "SGST", ""],
        ["", "", "", "", "", "", "", "%", "Amt", "%", "Amt"],
        ["Copier paper A4 75 GSM", "4802", "20", "Ream", "245.00", "0", "4,900.00", "6", "294.00", "6", "294.00"],
        ["Stapler, heavy duty", "8472", "10", "Nos", "180.00", "5", "1,710.00", "9", "153.90", "9", "153.90"],
        ["Total", "", "30", "", "", "", "6,610.00", "", "447.90", "", "447.90"],
    ]
    style = TableStyle(
        [
            ("FONT", (0, 0), (-1, -1), "Helvetica", 8),
            ("FONT", (0, 0), (-1, 1), "Helvetica-Bold", 8),
            ("BACKGROUND", (0, 0), (-1, 1), colors.HexColor("#dfe8f2")),
            ("LINEBELOW", (0, 1), (-1, 1), 0.8, colors.HexColor("#335577")),
            ("LINEABOVE", (0, -1), (-1, -1), 0.8, colors.HexColor("#335577")),
            ("SPAN", (7, 0), (8, 0)),
            ("SPAN", (9, 0), (10, 0)),
            ("ALIGN", (2, 0), (2, -1), "RIGHT"),
            ("ALIGN", (4, 0), (-1, -1), "RIGHT"),
            ("ALIGN", (7, 0), (10, 0), "CENTER"),
        ]
    )
    head = Table(
        [
            [
                Paragraph("<font size=15><b>Netravati Office Mart</b></font>", BODY),
                Paragraph("<font size=13><b>TAX INVOICE</b></font>", RIGHT),
            ],
            [
                Paragraph("18 Car Street, Mangaluru 575001<br/>GSTIN 29ZZZZZ1111Z1ZG<br/>Tel 00000 00000", BODY),
                Paragraph("Invoice Number: NOM/5521<br/>Invoice Date: 23-Sep-2026<br/>Due Date: 23-Oct-2026", RIGHT),
            ],
        ],
        colWidths=[90 * mm, 90 * mm],
        style=[("VALIGN", (0, 0), (-1, -1), "TOP")],
    )
    totals = Table(
        [
            ["Taxable Amount", "6,610.00"],
            ["CGST", "447.90"],
            ["SGST", "447.90"],
            ["Rounded Off", "0.20"],
            ["Invoice Total (Rs.)", "7,506.00"],
        ],
        colWidths=[40 * mm, 30 * mm],
        hAlign="RIGHT",
        style=[
            ("FONT", (0, 0), (-1, -1), "Helvetica", 9),
            ("FONT", (0, -1), (-1, -1), "Helvetica-Bold", 10),
            ("ALIGN", (1, 0), (1, -1), "RIGHT"),
        ],
    )
    doc("third-office.pdf").build(
        [
            head,
            Spacer(1, 5 * mm),
            Paragraph("<b>Bill To</b><br/>Meena Stores<br/>4 Hill Street, Dharwad<br/>GSTIN 29ZZZZZ2222Z1ZA", BODY),
            Spacer(1, 5 * mm),
            Table(c, colWidths=[42 * mm, 15 * mm, 10 * mm, 11 * mm, 15 * mm, 12 * mm, 18 * mm, 8 * mm, 17 * mm, 8 * mm, 17 * mm], style=style),
            Spacer(1, 5 * mm),
            totals,
        ]
    )


def lift():
    white = ParagraphStyle("w", parent=BODY, textColor=colors.white, fontSize=16, leading=20)
    pale = ParagraphStyle("p", parent=SMALL, textColor=colors.HexColor("#666666"))
    band = Table(
        [[Paragraph("<b>Musi Lift Care Private Limited</b>", white), Paragraph("INVOICE", ParagraphStyle("wr", parent=white, alignment=2))]],
        colWidths=[120 * mm, 60 * mm],
        style=[("BACKGROUND", (0, 0), (-1, -1), colors.HexColor("#22543d")), ("VALIGN", (0, 0), (-1, -1), "MIDDLE")],
    )
    info = Table(
        [
            [Paragraph("Invoice No", pale), Paragraph("Date", pale), Paragraph("Customer", pale), Paragraph("Customer GSTIN", pale)],
            ["LC-2026-1187", "28 Nov 2026", "Meena Stores, Dharwad", "29ZZZZZ2222Z1ZA"],
        ],
        colWidths=[38 * mm, 32 * mm, 62 * mm, 48 * mm],
        style=[("FONT", (0, 1), (-1, 1), "Helvetica-Bold", 9), ("LINEBELOW", (0, 1), (-1, 1), 0.4, colors.grey)],
    )
    work = Table(
        [
            ["Service", "SAC", "Amount"],
            ["Lift maintenance, October to December 2026", "998718", "18,000.00"],
            ["Emergency visit, 14 November", "998718", "1,500.00"],
            ["", "Sub Total", "19,500.00"],
            ["", "IGST @ 18%", "3,510.00"],
            ["", "Total Amount", "23,010.00"],
        ],
        colWidths=[110 * mm, 35 * mm, 35 * mm],
        style=[
            ("FONT", (0, 0), (-1, -1), "Helvetica", 9),
            ("FONT", (0, 0), (-1, 0), "Helvetica-Bold", 9),
            ("FONT", (1, -1), (-1, -1), "Helvetica-Bold", 10),
            ("ALIGN", (2, 0), (2, -1), "RIGHT"),
            ("LINEBELOW", (0, 0), (-1, 0), 0.8, colors.black),
            ("LINEABOVE", (1, 3), (-1, 3), 0.4, colors.grey),
        ],
    )
    doc("third-lift.pdf").build(
        [
            band,
            Paragraph("Plot 9, Uppal, Hyderabad 500039 | GSTIN 36ZZZZZ1111Z1ZL | care@example.com", pale),
            Spacer(1, 8 * mm),
            info,
            Spacer(1, 8 * mm),
            work,
            Spacer(1, 10 * mm),
            Paragraph("Pay to: Musi Lift Care Private Limited, XYZ Bank, A/c 000000000", SMALL),
        ]
    )


def grocery():
    lines = """\
                  KALI NADI AGENCIES
          Station Road, Belagavi 590016
  GSTIN : 29ZZZZZ1111Z1ZG        STATE : KARNATAKA (29)
--------------------------------------------------------------------------------
 To: MEENA STORES                              BILL NO  : KN8820
     DHARWAD                                   BILL DATE: 09-12-26
     GSTIN: 29ZZZZZ2222Z1ZA                    SALESMAN : RAVI
--------------------------------------------------------------------------------
 SN  PRODUCT NAME          HSN    MRP      QTY   RATE     GST%        AMOUNT
--------------------------------------------------------------------------------
 1   TOOR DAL 1KG          0713   135.00   48    112.50    5.00      5,400.00
 2   BATH SOAP 100G        3401    28.00   144    21.25   18.00      3,060.00
--------------------------------------------------------------------------------
     TOTAL                                 192                       8,460.00

 GST%     TAXABLE       CGST       SGST        TAXABLE AMT    :      8,460.00
  5.00    5,400.00     135.00     135.00       CGST AMT       :        410.40
 18.00    3,060.00     275.40     275.40       SGST AMT       :        410.40
                                               R.OFF          :         +0.20
                                               NET PAYABLE    :      9,281.00
--------------------------------------------------------------------------------
 E.&O.E.                                       for KALI NADI AGENCIES
""".splitlines()
    c = canvas.Canvas("third-grocery.pdf", pagesize=landscape(A5))
    text = c.beginText(12 * mm, 135 * mm)
    text.setFont("Courier", 9.5)
    text.setLeading(12)
    for line in lines:
        text.textLine(line)
    c.drawText(text)
    c.showPage()
    c.save()


def toner():
    c = canvas.Canvas("third-toner.pdf", pagesize=A4)
    w, h = A4

    def put(x, y, s, font="Helvetica", size=9):
        c.setFont(font, size)
        c.drawString(x * mm, h - y * mm, s)

    def right(x, y, s, font="Helvetica", size=9):
        c.setFont(font, size)
        c.drawRightString(x * mm, h - y * mm, s)

    put(18, 22, "Yamuna Print Supplies", "Helvetica-Bold", 17)
    put(18, 28, "Shop 31, Nehru Place, New Delhi 110019")
    put(18, 33, "GST Reg. No. 07ZZZZZ1111Z1ZM")
    right(192, 22, "Tax Invoice", "Helvetica-Bold", 13)
    right(192, 28, "Bill No. & Date")
    right(192, 33, "R-552 / 19.11.2026", "Helvetica-Bold", 10)
    put(18, 46, "Sold To", "Helvetica-Bold")
    put(18, 51, "Meena Stores, 4 Hill Street, Dharwad, Karnataka")
    put(18, 56, "GST Reg. No. 29ZZZZZ2222Z1ZA")
    c.setFillGray(0.9)
    c.rect(18 * mm, h - 70 * mm, 174 * mm, 7 * mm, stroke=0, fill=1)
    c.setFillGray(0)
    put(20, 68, "Product", "Helvetica-Bold")
    put(100, 68, "HSN Code", "Helvetica-Bold")
    right(135, 68, "Qty", "Helvetica-Bold")
    right(163, 68, "Unit Price", "Helvetica-Bold")
    right(190, 68, "Total", "Helvetica-Bold")
    for y, row in [
        (77, ("Toner cartridge, black", "8443", "3 pcs", "2,150.00", "6,450.00")),
        (84, ("Paper tray, 250 sheets", "8443", "1 pc", "980.00", "980.00")),
    ]:
        put(20, y, row[0])
        put(100, y, row[1])
        right(135, y, row[2])
        right(163, y, row[3])
        right(190, y, row[4])
    c.line(18 * mm, h - 89 * mm, 192 * mm, h - 89 * mm)
    for y, label, value in [
        (96, "Total Before Tax", "7,430.00"),
        (102, "Integrated Tax (IGST) 18%", "1,337.40"),
        (109, "Amount Payable", "8,767.40"),
    ]:
        right(163, y, label, "Helvetica-Bold" if y == 109 else "Helvetica")
        right(190, y, value, "Helvetica-Bold" if y == 109 else "Helvetica")
    put(18, 125, "Goods sold are not taken back. Warranty as given by the maker.")
    c.showPage()
    c.save()


for draw in (tiles, office, lift, grocery, toner):
    draw()
