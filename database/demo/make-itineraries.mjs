// Renders a plain sample itinerary PDF for every demo tour:
//   node database/demo/make-itineraries.mjs
import { mkdirSync, readFileSync, statSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium } from 'playwright';

const root = dirname(fileURLToPath(import.meta.url));
const { tours } = JSON.parse(readFileSync(join(root, 'content.json'), 'utf8'));
const MAX_BYTES = 200 * 1024;

const freeDays = [
    'A free day to explore at your own pace. Ask us for ideas, or simply rest and enjoy the neighbourhood.',
    'Free time in the morning. In the afternoon, an optional walk with your guide to a few local favourites.',
    'A slow day with no fixed plans: try the local food, do some shopping or take a long lunch.',
];

const escape = (text) =>
    String(text).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]);

function plan(tour) {
    const highlights = [...tour.highlights].sort((a, b) => a.order - b.order);
    const middle = tour.days - 2;
    const days = Array.from({ length: tour.days }, () => []);
    highlights.forEach((h, i) => days[1 + Math.floor((i * middle) / highlights.length)].push(h));

    return days.map((stops, i) => {
        const number = i + 1;
        if (number === 1) {
            return {
                title: 'Arrival',
                text: `Arrive in ${tour.countries.join(', ')}, meet your guide and check in. The rest of the day is yours to settle in.`,
                stops,
            };
        }
        if (number === tour.days) {
            return {
                title: 'Departure',
                text: 'Breakfast, then free time until your transfer to the airport. Safe travels home!',
                stops,
            };
        }
        if (stops.length === 0) {
            return { title: 'Free day', text: freeDays[i % freeDays.length], stops };
        }
        return { title: stops.map((s) => s.place).join(' and '), text: '', stops };
    });
}

function html(tour) {
    const days = plan(tour)
        .map(
            (day, i) => `
      <section class="day">
        <h2>Day ${i + 1}: ${escape(day.title)}</h2>
        ${day.text ? `<p>${escape(day.text)}</p>` : ''}
        ${day.stops.map((s) => `<p><strong>${escape(s.place)}.</strong> ${escape(s.description)}</p>`).join('')}
      </section>`,
        )
        .join('');

    return `<!doctype html>
<html lang="en"><head><meta charset="utf-8"><title>${escape(tour.name)}</title>
<style>
  @page { size: A4; margin: 18mm 18mm 22mm; }
  body { font-family: -apple-system, "Helvetica Neue", Arial, sans-serif; color: #1f2933; font-size: 10.5pt; line-height: 1.45; margin: 0; }
  header { border-bottom: 2px solid #0f766e; padding-bottom: 8px; margin-bottom: 14px; }
  .brand { color: #0f766e; font-weight: 700; letter-spacing: .08em; text-transform: uppercase; font-size: 9pt; }
  h1 { font-size: 20pt; margin: 4px 0 6px; }
  .meta { color: #52606d; }
  .day { break-inside: avoid; margin-bottom: 10px; }
  h2 { font-size: 12pt; margin: 0 0 3px; color: #0f766e; }
  p { margin: 0 0 4px; }
  footer { margin-top: 18px; padding-top: 6px; border-top: 1px solid #cbd2d9; color: #7b8794; font-size: 8.5pt; }
</style></head>
<body>
  <header>
    <div class="brand">Smart TT</div>
    <h1>${escape(tour.name)}</h1>
    <div class="meta">${escape(tour.countries.join(', '))} &middot; ${tour.days} days / ${tour.nights} nights</div>
  </header>
  ${days}
  <footer>Sample itinerary for the Smart TT demo. Not a real offer.</footer>
</body></html>`;
}

mkdirSync(join(root, 'itineraries'), { recursive: true });
const browser = await chromium.launch();
const page = await browser.newPage();
await page.route('**/*', (route) => (route.request().url().startsWith('data:') ? route.continue() : route.abort()));

for (const tour of tours) {
    const out = join(root, tour.itinerary_path);
    await page.setContent(html(tour), { waitUntil: 'load' });
    await page.pdf({ path: out, format: 'A4', printBackground: true });
    const size = statSync(out).size;
    if (size >= MAX_BYTES) throw new Error(`${out} is ${size} bytes, over ${MAX_BYTES}`);
    console.log(`${tour.itinerary_path} ${(size / 1024).toFixed(1)} KB`);
}

await browser.close();
