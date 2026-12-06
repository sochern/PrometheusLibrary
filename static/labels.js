/* Code 128 (B készlet) vonalkód SVG-ként + címkenyomtatás. */
'use strict';

/* Minták: 106 db 11 modulos bitsor (0–105), a python-barcode táblájából generálva. */
const CODE128 = [
  '11011001100','11001101100','11001100110','10010011000',
  '10010001100','10001001100','10011001000','10011000100',
  '10001100100','11001001000','11001000100','11000100100',
  '10110011100','10011011100','10011001110','10111001100',
  '10011101100','10011100110','11001110010','11001011100',
  '11001001110','11011100100','11001110100','11101101110',
  '11101001100','11100101100','11100100110','11101100100',
  '11100110100','11100110010','11011011000','11011000110',
  '11000110110','10100011000','10001011000','10001000110',
  '10110001000','10001101000','10001100010','11010001000',
  '11000101000','11000100010','10110111000','10110001110',
  '10001101110','10111011000','10111000110','10001110110',
  '11101110110','11010001110','11000101110','11011101000',
  '11011100010','11011101110','11101011000','11101000110',
  '11100010110','11101101000','11101100010','11100011010',
  '11101111010','11001000010','11110001010','10100110000',
  '10100001100','10010110000','10010000110','10000101100',
  '10000100110','10110010000','10110000100','10011010000',
  '10011000010','10000110100','10000110010','11000010010',
  '11001010000','11110111010','11000010100','10001111010',
  '10100111100','10010111100','10010011110','10111100100',
  '10011110100','10011110010','11110100100','11110010100',
  '11110010010','11011011110','11011110110','11110110110',
  '10101111000','10100011110','10001011110','10111101000',
  '10111100010','11110101000','11110100010','10111011110',
  '10111101110','11101011110','11110101110','11010000100',
  '11010010000','11010011100'
];
const CODE128_STOP = '1100011101011';
const CODE128_START_B = 104;

/** Csak a nyomtatható ASCII karakterek (32–126) kódolhatók Code 128 B-ben. */
function code128Safe(text) {
  return String(text || '').replace(/[^\x20-\x7e]/g, '').slice(0, 40);
}

/** Egy vonalkód SVG-je; üres szöveg esetén üres karakterlánc. */
function code128Svg(text) {
  const value = code128Safe(text);
  if (!value) return '';
  const codes = [CODE128_START_B];
  let checksum = CODE128_START_B;
  for (let i = 0; i < value.length; i++) {
    const v = value.charCodeAt(i) - 32;
    codes.push(v);
    checksum += v * (i + 1);
  }
  codes.push(checksum % 103);
  const bits = codes.map((c) => CODE128[c]).join('') + CODE128_STOP;
  const quiet = 10;
  let rects = '';
  for (let i = 0; i < bits.length;) {
    if (bits[i] === '1') {
      let j = i;
      while (j < bits.length && bits[j] === '1') j++;
      rects += `<rect x="${quiet + i}" y="0" width="${j - i}" height="40"/>`;
      i = j;
    } else { i++; }
  }
  const width = bits.length + quiet * 2;
  return `<svg viewBox="0 0 ${width} 40" preserveAspectRatio="none" fill="#000" role="img" aria-label="${esc(value)}">${rects}</svg>`;
}

/** A vonalkód tartalma: az ISBN, ennek hiányában "B" + azonosító. */
function labelBarcodeValue(label) {
  const isbn = code128Safe(label.isbn).replace(/\s+/g, '');
  return isbn || `B${label.id}`;
}

function labelHtml(label) {
  const value = labelBarcodeValue(label);
  return `<div class="label">
    <div><div class="loc">${esc(label.location_code || '—')}</div>
      <div class="ttl">${esc(label.title)}</div>
      <div class="aut">${esc(label.author || '')}</div></div>
    <div>${code128Svg(value)}<div class="code">${esc(value)}</div></div>
  </div>`;
}

/** Címkék előnézete és nyomtatása a megadott könyvazonosítókhoz. */
async function openLabelsDialog(ids) {
  if (!ids.length) return;
  let labels;
  try {
    const data = await api(`/books/labels?ids=${ids.join(',')}`);
    labels = data.items;
  } catch (err) { toast(err.message, true); return; }

  const sheet = `<div class="label-sheet">${labels.map(labelHtml).join('')}</div>`;
  const dlg = openDialog({
    title: `${t('nav_labels')} (${labels.length})`,
    body: `<div class="label-preview">${sheet}</div>`,
    footer: `<button type="button" class="btn" data-close>${esc(t('close'))}</button>
             <button type="button" class="btn btn-primary" id="labels-print">${icon('print')} ${esc(t('print'))}</button>`,
  });
  $('#labels-print', dlg).addEventListener('click', () => {
    $('#print-sheet').innerHTML = sheet;
    window.print();
  });
}
