// Written by scripts/symbols.mjs, never by hand.

/// The built-in symbols, by the name that an entry stores: what people call it, and the lines of its picture in a square
/// of 24.
const symbols = {
  'code': (
    'symbols.code',
    '''
M 16 18
L 22 12
L 16 6
M 8 6
L 2 12
L 8 18''',
  ),
  'cloud': (
    'symbols.cloud',
    '''
M 17.5 19
L 9 19
A 7 1 1 15.71 10
L 17.5 10
A 4.5 1 1 17.5 19''',
  ),
  'chat': (
    'symbols.chat',
    '''
M 22 17
A 2 0 1 20 19
L 6.828 19
A 2 0 0 5.414 19.586
L 3.212 21.788
A 0.71 0 1 2 21.286
L 2 5
A 2 0 1 4 3
L 20 3
A 2 0 1 22 5
Z''',
  ),
  'mail': (
    'symbols.mail',
    '''
M 22 7
L 13.009 12.727
A 2 0 1 11 12.727
L 2 7
M 4 4
L 20 4
A 2 0 1 22 6
L 22 18
A 2 0 1 20 20
L 4 20
A 2 0 1 2 18
L 2 6
A 2 0 1 4 4
Z''',
  ),
  'box': (
    'symbols.box',
    '''
M 11 21.73
A 2 0 0 13 21.73
L 20 17.73
A 2 0 0 21 16
L 21 8
A 2 0 0 20 6.27
L 13 2.27
A 2 0 0 11 2.27
L 4 6.27
A 2 0 0 3 8
L 3 16
A 2 0 0 4 17.73
Z
M 12 22
L 12 12
M 3.29 7
L 12 12
L 20.71 7
M 7.5 4.27
L 16.5 9.42''',
  ),
  'bank': (
    'symbols.bank',
    '''
M 10 18
L 10 11
M 11.119 2.205
A 2 0 1 12.881 2.205
L 20.721 6.051
A 0.5 0 1 20.5 7
L 3.5 7
A 0.5 0 1 3.28 6.051
Z
M 14 18
L 14 11
M 18 18
L 18 11
M 3 22
L 21 22
M 6 18
L 6 11''',
  ),
  'cart': (
    'symbols.cart',
    '''
M 2.05 2.05
L 3.149 2.022
A 1 0 1 4.157 2.837
L 6.847 17.184
A 1 0 0 7.83 18
L 18 18
M 4.563 5
L 20.998 5
A 1 0 1 21.979 6.204
L 20.953 12.43
A 2 0 1 18.962 14
L 6.25 14
M 16 20
A 2 1 1 20 20
A 2 1 1 16 20
Z
M 6 20
A 2 1 1 10 20
A 2 1 1 6 20
Z''',
  ),
  'game': (
    'symbols.game',
    '''
M 6 11
L 10 11
M 8 9
L 8 13
M 15 12
L 15.01 12
M 18 10
L 18.01 10
M 17.32 5
L 6.68 5
A 4 0 0 2.702 8.59
L 2.685 8.742
C 2.604 9.416 2 14.456 2 16
A 3 0 0 5 19
C 6 19 6.5 18.5 7 18
L 8.414 16.586
A 2 0 1 9.828 16
L 14.172 16
A 2 0 1 15.586 16.586
L 17 18
C 17.5 18.5 18 19 19 19
A 3 0 0 22 16
C 22 14.455 21.396 9.416 21.315 8.742
Q 21.305 8.667 21.298 8.591
A 4 0 0 17.32 5''',
  ),
  'home': (
    'symbols.home',
    '''
M 15 21
L 15 13
A 1 0 0 14 12
L 10 12
A 1 0 0 9 13
L 9 21
M 3 10
A 2 0 1 3.709 8.472
L 10.709 2.472
A 2 0 1 13.291 2.472
L 20.291 8.472
A 2 0 1 21 10
L 21 19
A 2 0 1 19 21
L 5 21
A 2 0 1 3 19
Z''',
  ),
  'key': (
    'symbols.key',
    '''
M 2.586 17.414
A 2 0 0 2 18.828
L 2 21
A 1 0 0 3 22
L 6 22
A 1 0 0 7 21
L 7 20
A 1 0 1 8 19
L 9 19
A 1 0 0 10 18
L 10 17
A 1 0 1 11 16
L 11.172 16
A 2 0 0 12.586 15.414
L 13.4 14.6
A 6.5 1 0 9.4 10.6
Z
M 16 7.5
A 0.5 1 1 17 7.5
A 0.5 1 1 16 7.5
Z''',
  ),
  'shield': (
    'symbols.shield',
    '''
M 20 13
C 20 18 16.5 20.5 12.34 21.95
A 1 0 1 11.67 21.94
C 7.5 20.5 4 18 4 13
L 4 6
A 1 0 1 5 5
C 7 5 9.5 3.8 11.24 2.28
A 1.17 0 1 12.76 2.28
C 14.51 3.81 17 5 19 5
A 1 0 1 20 6
Z''',
  ),
  'globe': (
    'symbols.globe',
    '''
M 2 12
A 10 1 1 22 12
A 10 1 1 2 12
Z
M 12 2
A 14.5 0 0 12 22
A 14.5 0 0 12 2
M 2 12
L 22 12''',
  ),
  'star': (
    'symbols.star',
    '''
M 11.525 2.295
A 0.53 0 1 12.475 2.295
L 14.785 6.974
A 2.12 0 0 16.38 8.134
L 21.546 8.89
A 0.53 0 1 21.84 9.794
L 18.104 13.432
A 2.12 0 0 17.493 15.31
L 18.375 20.45
A 0.53 0 1 17.604 21.01
L 12.986 18.582
A 2.12 0 0 11.013 18.582
L 6.396 21.01
A 0.53 0 1 5.626 20.45
L 6.507 15.311
A 2.12 0 0 5.896 13.432
L 2.16 9.795
A 0.53 0 1 2.454 8.889
L 7.619 8.134
A 2.12 0 0 9.216 6.974
Z''',
  ),
};

/// Of these pictures
const symbolsLicence = '''
ISC License

Copyright (c) 2026 Lucide Icons and Contributors

Permission to use, copy, modify, and/or distribute this software for any
purpose with or without fee is hereby granted, provided that the above
copyright notice and this permission notice appear in all copies.

THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES
WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF
MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR
ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN
ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF
OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.

---

The following Lucide icons are derived from the Feather project:

airplay, alert-circle, alert-octagon, alert-triangle, aperture, arrow-down-circle, arrow-down-left, arrow-down-right, arrow-down, arrow-left-circle, arrow-left, arrow-right-circle, arrow-right, arrow-up-circle, arrow-up-left, arrow-up-right, arrow-up, at-sign, calendar, cast, check, chevron-down, chevron-left, chevron-right, chevron-up, chevrons-down, chevrons-left, chevrons-right, chevrons-up, circle, clipboard, clock, code, columns, command, compass, corner-down-left, corner-down-right, corner-left-down, corner-left-up, corner-right-down, corner-right-up, corner-up-left, corner-up-right, crosshair, database, divide-circle, divide-square, dollar-sign, download, external-link, feather, frown, hash, headphones, help-circle, info, italic, key, layout, life-buoy, link-2, link, loader, lock, log-in, log-out, maximize, meh, minimize, minimize-2, minus-circle, minus-square, minus, monitor, moon, more-horizontal, more-vertical, move, music, navigation-2, navigation, octagon, pause-circle, percent, plus-circle, plus-square, plus, power, radio, rss, search, server, share, shopping-bag, sidebar, smartphone, smile, square, table-2, tablet, target, terminal, trash-2, trash, triangle, tv, type, upload, x-circle, x-octagon, x-square, x, zoom-in, zoom-out

The MIT License (MIT) (for the icons listed above)

Copyright (c) 2013-present Cole Bemis

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
''';
