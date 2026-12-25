export {};

const focusable =
    'a[href], button:not([disabled]), input:not([disabled]), select, textarea, [tabindex]:not([tabindex="-1"])';

function setMenu(trigger: HTMLElement, open: boolean): void {
    const panel = document.getElementById(trigger.dataset.menu ?? '');
    if (!panel) return;
    trigger.setAttribute('aria-expanded', String(open));
    panel.toggleAttribute('data-open', open);
}

function openMenus(): HTMLElement[] {
    return [...document.querySelectorAll<HTMLElement>('[data-menu][aria-expanded="true"]')];
}

let opener: HTMLElement | null = null;

function modal(): HTMLElement | null {
    return document.querySelector<HTMLElement>('[data-modal][data-open]');
}

function openModal(id: string, trigger: HTMLElement): void {
    const element = document.getElementById(id);
    if (!element) return;
    opener = trigger;
    element.setAttribute('data-open', '');
    trigger.setAttribute('aria-expanded', 'true');
    element.querySelector<HTMLElement>(focusable)?.focus();
}

function closeModal(): void {
    const element = modal();
    if (!element) return;
    element.removeAttribute('data-open');
    opener?.setAttribute('aria-expanded', 'false');
    opener?.focus();
    opener = null;
}

document.addEventListener('click', (event) => {
    const target = event.target as HTMLElement;

    const trigger = target.closest<HTMLElement>('[data-menu]');
    for (const menu of openMenus()) {
        const panel = document.getElementById(menu.dataset.menu ?? '');
        if (menu !== trigger && panel && !panel.contains(target) && panel.dataset.dismiss !== 'never')
            setMenu(menu, false);
    }
    if (trigger) {
        event.preventDefault();
        setMenu(trigger, trigger.getAttribute('aria-expanded') !== 'true');
        return;
    }

    const open = target.closest<HTMLElement>('[data-modal-open]');
    if (open) {
        event.preventDefault();
        openModal(open.dataset.modalOpen ?? '', open);
        return;
    }

    if (target.closest('[data-modal-close]') || target.hasAttribute('data-modal-backdrop')) {
        event.preventDefault();
        closeModal();
    }
});

document.addEventListener('keydown', (event) => {
    if (event.key === 'Escape') {
        if (modal()) {
            closeModal();
            return;
        }
        for (const menu of openMenus()) {
            setMenu(menu, false);
            menu.focus();
        }
        return;
    }

    const element = modal();
    if (event.key !== 'Tab' || !element) return;
    const items = [...element.querySelectorAll<HTMLElement>(focusable)];
    const first = items[0];
    const last = items[items.length - 1];
    if (event.shiftKey && document.activeElement === first) {
        event.preventDefault();
        last?.focus();
    } else if (!event.shiftKey && document.activeElement === last) {
        event.preventDefault();
        first?.focus();
    }
});
