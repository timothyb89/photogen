# polymaker.json

**What it is.** Polymaker's published color (as `#rrggbb`) and transmission
distance (TD, in mm) for 193 of its filaments, in 16 product lines, as
photogen ships them for someone starting a library (the first-run wizard).
They are the maker's figures, not measurements made by photogen: a weaker
guide than a filament measured from a printed chart.

**Whose it is.** The figures are Polymaker's. They ship with photogen by the
user's decision of 2026-12-11 (`docs/roadmap.md`, Decisions).

**Where it came from.** Polymaker's spreadsheet `Hex and TD Info.xlsx`
(columns SKU, Product Name, Color Name, HEX Code, TD), converted on
2026-12-11 by a one-off script kept outside the repository. The rules, and
how many rows each kept and dropped, are in `docs/findings.md` (2026-12-11,
"Polymaker's published list"). In short:

- 1,467 rows, 169 blank. Rows with no TD above zero (914, in 93 product
  lines, among them every line that is not PLA or CoPE) are dropped, since
  nothing can be planned without a TD; so are rows giving two colors or none
  (3). 381 rows are kept.
- Product lines listed under an older name are filed under the line sold
  now: PolyTerra PLA as Panchroma Matte PLA, PolyTerra PLA+ as Panchroma
  Satin PLA, PolyTerra PLA Marble as Panchroma Marble PLA, PolyLite PLA
  Starlight, Luminous and Galaxy as Panchroma's. The mixed Panchroma PLA
  lists (and refills) go by the color name's first word: Matte, Silk,
  Starlight, Marble, else Panchroma PLA.
- A color listed more than once is kept once (121 were), with the values
  of the row under its line's own name; three disagreed (Matte Pastel Ice,
  TD 1.8 against 0.1; Satin Blue and Satin Black, colors).
- Brand is Panchroma, name the sheet's color name; CoPE colors are named
  "CoPE …" and the one production line "Production Matte …", so no two
  share a brand and name. Material is PLA, or CoPE.
- One hex value held a stray character (`#�777E71`), dropped.

Each entry keeps its product line, the SKUs it was listed under and, where
merged, the sheet's other product lines (`also_listed_under`).
