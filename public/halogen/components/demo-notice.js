// The panel's demo notice: this is a demo, changes are public, and when the sample content was last reset.
class DemoNotice extends HTMLElement {
    async connectedCallback() {
        const response = await fetch('/demo/roles', { headers: { Accept: 'application/json' } });
        if (!response.ok) return;

        const { reset_at: resetAt } = await response.json();
        const day = resetAt ? ` The sample content was last reset on ${resetAt.slice(0, 10)}.` : '';

        this.className = 'block rounded-md bg-amber-100 px-4 py-2 text-sm text-amber-900';
        this.setAttribute('role', 'note');
        this.textContent = `This is a demo. Changes you make are public.${day}`;
    }
}

customElements.define('smart-tt-demo-notice', DemoNotice);
