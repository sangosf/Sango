// Source: https://github.com/lucide-icons/lucide/tree/main/icons
// MonitorPlay, RadioTower, Gamepad, ClockFading and Play are ISC. Link and RefreshCw have Feather (MIT) origins.
export const LUCIDE_NOTICE = `<!--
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

MIT License (Link and RefreshCw icons)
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
-->`;

export const icon = (paths) => `<svg class="lucide" aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">${paths}</svg>`;

export const MONITOR_PLAY_ICON = icon(`<path d="M15.033 9.44a.647.647 0 0 1 0 1.12l-4.065 2.352a.645.645 0 0 1-.968-.56V7.648a.645.645 0 0 1 .967-.56z"/><path d="M12 17v4"/><path d="M8 21h8"/><rect x="2" y="3" width="20" height="14" rx="2"/>`);
export const HOUSE_ICON = icon(`<path d="M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8"/><path d="M3 10a2 2 0 0 1 .709-1.528l7-5.999a2 2 0 0 1 2.582 0l7 5.999A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>`);
export const GAMEPAD_ICON = icon(`<path d="M6 12h4M8 10v4M15 13h.01M18 11h.01"/><rect x="2" y="6" width="20" height="12" rx="2"/>`);
export const CLOCK_FADING_ICON = icon(`<path d="M12 2a10 10 0 0 1 7.38 16.75"/><path d="M12 6v6l4 2"/><path d="M2.5 8.875a10 10 0 0 0-.5 3"/><path d="M2.83 16a10 10 0 0 0 2.43 3.4"/><path d="M4.636 5.235a10 10 0 0 1 .891-.857"/><path d="M8.644 21.42a10 10 0 0 0 7.631-.38"/>`);
// The Play glyph (U+E13C) from Sango's lucide-icons 1.80.0 font.
export const PLAY_ICON = `<svg class="lucide" aria-hidden="true" viewBox="0 0 24 24" fill="currentColor"><path d="
  M6.432 2.064Q5.52 2.232 4.86 2.904 4.2 3.576 4.056 4.464 4.008 4.728 4.008 12 4.008 19.272 4.056 19.536
  4.2 20.424 4.872 21.096 5.784 22.032 7.128 21.984 7.464 21.96 7.716 21.9 7.968 21.84 8.256 21.72
  8.472 21.624 14.412 18.156 20.352 14.688 20.64 14.496 21.048 14.232 21.36 13.836 21.672 13.44 21.828 12.972
  21.984 12.504 21.984 12 21.984 11.496 21.84 11.016 21.504 10.104 20.712 9.552 20.52 9.408 14.544 5.928
  8.568 2.448 8.352 2.328 7.92 2.112 7.404 2.04 6.888 1.968 6.432 2.064Z
  M7.392 4.104Q7.608 4.176 13.62 7.692 19.632 11.208 19.716 11.292 19.8 11.376 19.896 11.568 19.944 11.688 19.968 11.772
  19.992 11.856 19.992 12 19.992 12.144 19.968 12.228 19.944 12.312 19.896 12.432 19.8 12.624 19.704 12.72
  19.608 12.816 13.5 16.368 7.392 19.92 7.212 19.968 7.032 20.016 6.864 19.992 6.312 19.872 6.096 19.416
  L6.024 19.248 6.024 4.752 6.096 4.584Q6.264 4.224 6.648 4.08 7.032 3.936 7.392 4.104Z"/></svg>`;
export const LINK_ICON = icon(`<path d="m11 6 1.5-1.5a5 5 0 018.415 3.51A5 5 0 0119.5 11.5L18 13"/><path d="m13 18-1.5 1.5a5 5 0 01-8.415-3.51A5 5 0 014.5 12.5L6 11"/><path d="m9 15 6-6"/>`);
export const RADIO_TOWER_ICON = icon(`<path d="M4.9 16.1C1 12.2 1 5.8 4.9 1.9"/><path d="M7.8 4.7a6.14 6.14 0 0 0-.8 7.5"/><circle cx="12" cy="9" r="2"/><path d="M16.2 4.8c2 2 2.26 5.11.8 7.47"/><path d="M19.1 1.9a9.96 9.96 0 0 1 0 14.1"/><path d="M9.5 18h5"/><path d="m8 22 4-11 4 11"/>`);
export const REFRESH_ICON = icon(`<path d="M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8"/><path d="M21 3v5h-5"/><path d="M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16"/><path d="M8 16H3v5"/>`);
