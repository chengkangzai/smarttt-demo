import { registerHalogenElement } from '@halogenhq/core/registry';

// The demo's own pieces of the panel. They show nothing unless the site is the demo.
registerHalogenElement('DemoSignIn', 'smart-tt-demo-sign-in', () => import('./components/demo-sign-in.js'));
registerHalogenElement('DemoNotice', 'smart-tt-demo-notice', () => import('./components/demo-notice.js'));
