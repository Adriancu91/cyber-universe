// P6-TUF-89 step 6b: the document /bin/pdf-std turns into a PDF on Cyber Universe OS (scenario `pdf-std`).
// tools/after-pdf-std.sh reads the PDF back on Linux and looks for the texts and sums below.
#set document(title: "Factura 7", author: "Cyber Universe OS")
#set page(paper: "a4", margin: 2cm, numbering: "1 / 1")
#set text(font: "Go", size: 11pt, lang: "ro")
#set par(justify: true)

= Factură nr. 7

Client: *Țesătoria Șerban*, str. Ăla și ăla nr. 3.

#let linii = (("Pânză", 3, 250.5), ("Ață", 10, 12), ("Nasturi", 100, 0.5))
#let suma(l) = l.at(1) * l.at(2)

#table(
  columns: 4,
  align: (left, right, right, right),
  [*Produs*], [*Cantitate*], [*Preț*], [*Valoare*],
  ..linii.map(l => (l.at(0), str(l.at(1)), str(l.at(2)), str(suma(l)))).flatten(),
)

Total de plată: *#linii.map(suma).sum() lei* (#linii.len() produse).

Nota din fișier: #read("nota.txt").trim()

Data: #datetime.today().display("[year]-[month]-[day]")

#pagebreak()

= Pagina a doua

#for i in range(1, 4) [
  - Rândul #i: #lorem(12)
]

#lorem(150)
