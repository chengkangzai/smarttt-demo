import '../css/app.css';
import './behaviour';

function setupCarousel(root: HTMLElement): void {
    const track = root.querySelector<HTMLElement>('[data-carousel-track]');
    const dotsBox = root.querySelector<HTMLElement>('[data-carousel-dots]');
    if (!track || !dotsBox) return;
    const slides = [...track.children] as HTMLElement[];
    const wide = window.matchMedia('(min-width: 768px)');

    const step = (): number => (slides[1] ? slides[1].offsetLeft - slides[0].offsetLeft : track.clientWidth);
    const current = (): number => Math.round(track.scrollLeft / Math.max(step(), 1));

    function mark(): void {
        const active = current();
        dotsBox?.querySelectorAll('button').forEach((dot, index) => {
            dot.setAttribute('aria-current', String(index === active));
            dot.classList.toggle('bg-gray-700', index === active);
            dot.classList.toggle('bg-gray-300', index !== active);
        });
    }

    function build(): void {
        const count = Math.max(1, slides.length - (wide.matches ? 3 : 1) + 1);
        dotsBox?.replaceChildren(
            ...Array.from({ length: count }, (_, index) => {
                const dot = document.createElement('button');
                dot.type = 'button';
                dot.setAttribute('aria-label', `${dotsBox.dataset.label ?? ''} ${index + 1}`);
                dot.className = 'h-2.5 w-2.5 rounded-full';
                dot.addEventListener('click', () => track?.scrollTo({ left: index * step(), behavior: 'smooth' }));
                return dot;
            }),
        );
        mark();
    }

    track.setAttribute('data-ready', '');
    track.addEventListener('scroll', mark, { passive: true });
    wide.addEventListener('change', build);
    build();
}

document.querySelectorAll<HTMLElement>('[data-carousel]').forEach(setupCarousel);
