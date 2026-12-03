// With @playwright/test and its Chromium browser installed, run from the repo root:
// npx playwright test test/web/usb-guidance.spec.mjs --workers=1
import { fileURLToPath } from 'node:url';
import { expect, test } from '@playwright/test';

const bundle = fileURLToPath(new URL('../../dist/index.html', import.meta.url));
const chrome = 'Mozilla/5.0 (Windows NT 10.0) AppleWebKit/537.36 Chrome/158.0.0.0 Safari/537.36';
const android = 'Mozilla/5.0 (Linux; Android 17; Pixel) AppleWebKit/537.36 Chrome/158.0.0.0 Mobile Safari/537.36';
const safari = 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 Version/18.0 Safari/605.1.15';
const desktopAdvice = 'Use Chrome or Edge on a computer.';
const iosAdvice = 'iPhone and iPad browsers cannot talk to USB DACs.';
const updateAdvice = 'Use an up-to-date Chrome or Edge on a computer.';
const normalAdvice = 'Plug in your DAC, then connect. Nothing is written until you hold Send.';

test.use({ browserName: 'chromium' });
test.describe.configure({ timeout: 8_000 });

async function openDacDialog(page, { ua, secure = true, hid = false, bridge = false, unreadableUa = false }) {
    // Use a real secure/insecure origin distinction and keep the shipped CSP intact.
    // Routing serves the local bundle without a network request or a web server.
    const url = `${secure ? 'https' : 'http'}://kurvaeq.test/`;
    await page.route(url, route => route.fulfill({ path: bundle, contentType: 'text/html' }));
    await page.addInitScript(({ ua, hid, bridge, unreadableUa }) => {
        Object.defineProperty(navigator, 'userAgent', {
            get() {
                if (unreadableUa) throw new Error('User agent unavailable');
                return ua;
            },
        });
        Object.defineProperty(navigator, 'hid', {
            configurable: true,
            value: hid ? Object.assign(new EventTarget(), { getDevices: async () => [] }) : undefined,
        });
        if (bridge) window.ContourAndroid = { listDevices: () => '[]' };
    }, { ua, hid, bridge, unreadableUa });

    await page.goto(url);
    expect(await page.evaluate(() => window.isSecureContext)).toBe(secure);
    await page.getByRole('banner').getByRole('button', { name: 'Connect DAC' }).click();
    const dialog = page.getByRole('dialog').filter({ has: page.getByRole('heading', { name: 'DAC', exact: true }) });
    return {
        dialog,
        connect: dialog.getByRole('button', { name: 'Connect DAC', exact: true }),
    };
}

const unavailableCases = [
    ['insecure Android page', { ua: android, secure: false }, [
        'USB access needs a secure page.',
        'https://kurvaeq.vercel.app',
    ]],
    ['iPhone using Chrome', { ua: 'Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 CriOS/130.0 Mobile/15E148 Safari/604.1' }, [
        iosAdvice, desktopAdvice,
    ]],
    ['iPad using a mobile user agent', { ua: 'Mozilla/5.0 (iPad; CPU OS 18_0 like Mac OS X) AppleWebKit/605.1.15 Version/18.0 Mobile/15E148 Safari/604.1' }, [
        iosAdvice, desktopAdvice,
    ]],
    ['iPad identifying as Macintosh with a Mobile token', { ua: safari.replace('Safari/', 'Mobile/15E148 Safari/') }, [
        iosAdvice, desktopAdvice,
    ]],
    ['Android Chrome without exposed WebHID', { ua: android }, [
        'Chrome 158 or later and Android 17 (API 37) or later',
        'You can still edit profiles here and send them later.',
    ]],
    ['desktop Firefox', { ua: 'Mozilla/5.0 (X11; Linux x86_64; rv:130.0) Gecko/20100101 Firefox/130.0' }, [
        desktopAdvice,
    ]],
    ['desktop Safari', { ua: safari }, [desktopAdvice]],
    ['Chrome with a Safari compatibility token', { ua: chrome }, [updateAdvice]],
    ['Chromium with a Safari compatibility token', { ua: chrome.replace('Chrome/', 'Chromium/') }, [updateAdvice]],
    ['empty user agent', { ua: '' }, [updateAdvice]],
    ['unreadable user agent', { unreadableUa: true }, [updateAdvice]],
];

for (const [name, environment, advice] of unavailableCases) {
    test(`${name} gets actionable guidance when USB is unavailable`, async ({ page }) => {
        const { dialog, connect } = await openDacDialog(page, environment);
        await expect(connect).toBeDisabled();
        for (const text of advice) {
            await expect(dialog.getByText(text, { exact: false })).toBeVisible();
        }
    });
}

for (const [name, environment] of [
    ['WebHID', { ua: android, hid: true }],
    ['the Android bridge', { ua: android, bridge: true }],
]) {
    test(`${name} keeps the normal connection instructions`, async ({ page }) => {
        const { dialog, connect } = await openDacDialog(page, environment);
        await expect(connect).toBeEnabled();
        await expect(dialog.getByText(normalAdvice, { exact: true })).toBeVisible();
    });
}

test('losing WebHID after opening the dialog shows the platform guidance on connect', async ({ page }) => {
    const { connect } = await openDacDialog(page, { ua: android, hid: true });
    await expect(connect).toBeEnabled();
    await page.evaluate(() => Object.defineProperty(navigator, 'hid', { value: undefined }));
    await connect.click();
    // The toast sits outside the open modal, so locate it through its DOM role attribute.
    await expect(page.locator('.toast[role="status"]')).toContainText(
        /Could not connect: .*Chrome 158 or later and Android 17 \(API 37\) or later/,
    );
});
