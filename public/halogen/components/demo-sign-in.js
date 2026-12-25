// The demo's login page: a button for each role in place of the email and password form.
// `/demo/roles` answers 404 when the site is not the demo, and then nothing is shown.
class DemoSignIn extends HTMLElement {
    async connectedCallback() {
        const response = await fetch('/demo/roles', { headers: { Accept: 'application/json' } });
        if (!response.ok) return;

        const { roles } = await response.json();
        // The email and password form is the next element. Its own `display` would beat the `hidden` attribute.
        const form = this.nextElementSibling;
        if (form?.tagName === 'FORM') form.style.display = 'none';

        const heading = document.createElement('p');
        heading.className = 'text-sm font-medium';
        heading.textContent = 'Try the demo as';

        const message = document.createElement('p');
        message.className = 'text-sm text-destructive';
        message.setAttribute('role', 'alert');

        const buttons = roles.map(({ role, label }) => {
            const button = document.createElement('button');
            button.type = 'button';
            button.textContent = label;
            button.className =
                'inline-flex h-9 w-full items-center justify-center rounded-md border px-4 text-sm font-medium hover:bg-accent';
            button.addEventListener('click', () => this.#signIn(role, message));
            return button;
        });

        const list = document.createElement('div');
        list.className = 'grid gap-2';
        list.append(...buttons);

        this.className = 'grid gap-3';
        this.replaceChildren(heading, list, message);
    }

    async #signIn(role, message) {
        const token = document.cookie
            .split('; ')
            .find((cookie) => cookie.startsWith('XSRF-TOKEN='))
            ?.slice('XSRF-TOKEN='.length);
        const response = await fetch(`/demo/sign-in/${role}`, {
            method: 'POST',
            headers: { Accept: 'application/json', ...(token && { 'X-XSRF-TOKEN': decodeURIComponent(token) }) },
        });

        if (response.ok) {
            // Back to the page of the panel that sent the visitor to sign in, such as the form to book a departure.
            const { redirect } = await response.json().catch(() => ({}));
            window.location.assign(
                typeof redirect === 'string' && /^\/admin([/?]|$)/.test(redirect) ? redirect : '/admin',
            );
        } else {
            message.textContent = 'The demo could not sign you in. Please try again in a minute.';
        }
    }
}

customElements.define('smart-tt-demo-sign-in', DemoSignIn);
