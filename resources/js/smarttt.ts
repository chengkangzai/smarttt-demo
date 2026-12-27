import '../css/smarttt.css';
import './behaviour.ts?demo';

// Where the panel sits beside the board, hovering or focusing a row chooses it. Elsewhere a tap opens the tour.
const beside = window.matchMedia('(min-width: 1060px)');
const rows = [...document.querySelectorAll<HTMLAnchorElement>('[data-board] [data-board-row]')];
const photo = document.querySelector<HTMLImageElement>('#panel-photo');
const line = document.getElementById('panel-line');
const link = document.getElementById('panel-link') as HTMLAnchorElement | null;

function choose(row: HTMLAnchorElement): void {
    if (!photo || !line || !link) return;
    rows.forEach((other) => other.toggleAttribute('data-chosen', other === row));
    if (row.dataset.photo) {
        photo.src = row.dataset.photo;
        photo.alt = row.dataset.alt ?? '';
        photo.hidden = false;
    } else {
        photo.hidden = true;
    }
    line.textContent = row.dataset.line ?? '';
    link.href = row.href;
}

for (const row of rows) {
    const pick = (): void => {
        if (beside.matches) choose(row);
    };
    row.addEventListener('mouseenter', pick);
    row.addEventListener('focus', pick);
}
