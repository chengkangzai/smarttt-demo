// Visual check: compares the site without DEMO_MODE, with the sample content, with saved screenshots of it.
//   node visual.mjs capture <base-url>   save reference screenshots
//   node visual.mjs compare <base-url>   score each page, exit 1 when any is below 95%
import { mkdir, readFile, rm, writeFile } from 'node:fs/promises';
import path from 'node:path';
import pixelmatch from 'pixelmatch';
import { chromium } from 'playwright';
import { PNG } from 'pngjs';

const MAX_DIFF_RATIO = 0.05;
const root = import.meta.dirname;
const [mode, baseUrl] = process.argv.slice(2);

if (!['capture', 'compare'].includes(mode) || !baseUrl) {
    console.error('Usage: node visual.mjs <capture|compare> <base-url>');
    process.exit(2);
}

const viewports = [
    { width: 390, height: 844 },
    { width: 768, height: 1024 },
    { width: 1440, height: 900 },
];
const pages = [
    { name: 'home-en', url: '/', locale: 'en' },
    { name: 'home-ms', url: '/', locale: 'ms' },
    { name: 'home-zh', url: '/', locale: 'zh' },
    { name: 'search-en', url: '/tours/search', locale: 'en' },
    { name: 'tour-bali-en', url: '/tours/bali-temples-and-rice-terraces', locale: 'en' },
    { name: 'tour-ha-long-bay-en', url: '/tours/ha-long-bay-and-hanoi', locale: 'en' },
    { name: 'tour-paris-en', url: '/tours/paris-classics', locale: 'en' },
];

// The home page picks a random hero image, so both sides are given this one.
const hero = `data:image/jpeg;base64,${(await readFile(path.join(root, 'hero.jpg'))).toString('base64')}`;

async function screenshot(context, page) {
    const tab = await context.newPage();
    await tab.goto(new URL(`/locale/${page.locale}`, baseUrl).href);
    const response = await tab.goto(new URL(page.url, baseUrl).href, { waitUntil: 'load' });
    if (response.status() !== 200) throw new Error(`${page.name}: HTTP ${response.status()}`);

    await tab.evaluate(async (heroImage) => {
        if (location.pathname === '/') {
            const element = document.querySelector('[style*="background-image"]');
            if (!element) throw new Error('The home page has no hero image to pin.');
            element.style.backgroundImage = `url("${heroImage}")`;
        }
        for (let y = 0; y < document.body.scrollHeight; y += 400) {
            window.scrollTo(0, y);
            await new Promise((resolve) => setTimeout(resolve, 60));
        }
        window.scrollTo(0, 0);
        await document.fonts.ready;
        await Promise.all([...document.images].map((image) => image.decode().catch(() => {})));
    }, hero);
    await tab.waitForLoadState('networkidle');
    await tab.waitForTimeout(500);

    const image = await tab.screenshot({ fullPage: true, animations: 'disabled', caret: 'hide' });
    await tab.close();
    return image;
}

function pad(image, width, height) {
    const padded = new PNG({ width, height });
    PNG.bitblt(image, padded, 0, 0, image.width, image.height, 0, 0);
    return padded;
}

// Any area that only one of the two screenshots covers counts as different.
function compare(expected, actual) {
    const width = Math.max(expected.width, actual.width);
    const height = Math.max(expected.height, actual.height);
    const diff = new PNG({ width, height });
    const pixels = pixelmatch(
        pad(expected, width, height).data,
        pad(actual, width, height).data,
        diff.data,
        width,
        height,
        { threshold: 0.2 },
    );
    return { ratio: pixels / (width * height), diff };
}

const baseline = path.join(root, 'baseline');
const output = path.join(root, 'output');
if (mode === 'compare') await rm(output, { recursive: true, force: true });
await mkdir(mode === 'capture' ? baseline : output, { recursive: true });

const browser = await chromium.launch();
const rows = [];
for (const viewport of viewports) {
    const context = await browser.newContext({ viewport, deviceScaleFactor: 1 });
    for (const page of pages) {
        const file = `${page.name}-${viewport.width}.png`;
        const actual = await screenshot(context, page);
        if (mode === 'capture') {
            await writeFile(path.join(baseline, file), actual);
            console.log(`saved ${file}`);
            continue;
        }
        const actualPng = PNG.sync.read(actual);
        const expectedPng = PNG.sync.read(await readFile(path.join(baseline, file)));
        const { ratio, diff } = compare(expectedPng, actualPng);
        await writeFile(path.join(output, file), actual);
        await writeFile(path.join(output, file.replace('.png', '.diff.png')), PNG.sync.write(diff));
        rows.push({
            page: page.name,
            width: viewport.width,
            match: `${((1 - ratio) * 100).toFixed(2)}%`,
            height: `${actualPng.height} (saved ${expectedPng.height})`,
            pass: ratio <= MAX_DIFF_RATIO,
        });
    }
    await context.close();
}
await browser.close();

if (mode === 'compare') {
    console.table(rows);
    const table = [
        '| Page | Width | Match | Height | Pass |',
        '| --- | --- | --- | --- | --- |',
        ...rows.map((r) => `| ${r.page} | ${r.width} | ${r.match} | ${r.height} | ${r.pass ? 'yes' : 'NO'} |`),
    ].join('\n');
    await writeFile(path.join(output, 'scores.md'), `${table}\n`);
    if (rows.some((row) => !row.pass)) process.exit(1);
}
