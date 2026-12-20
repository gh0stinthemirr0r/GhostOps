import { writable, derived, get } from 'svelte/store';
import en from './locales/en.json';

type LocaleKey = keyof typeof en;
type LocaleData = Record<LocaleKey, string>;

const locales: Record<string, () => Promise<{ default: LocaleData }>> = {
    en: () => Promise.resolve({ default: en as unknown as LocaleData }),
    es: () => import('./locales/es.json') as unknown as Promise<{ default: LocaleData }>,
    ja: () => import('./locales/ja.json') as unknown as Promise<{ default: LocaleData }>,
};

export const locale = writable<string>('en');
export const translations = writable<LocaleData>(en as unknown as LocaleData);

export const supportedLocales = [
    { code: 'en', label: 'English' },
    { code: 'es', label: 'Español' },
    { code: 'ja', label: '日本語' },
];

export async function setLocale(code: string): Promise<void> {
    if (code in locales) {
        const module = await locales[code]();
        translations.set(module.default);
        locale.set(code);
        try { localStorage?.setItem('ghostops-locale', code); } catch {}
    }
}

export function initLocale(): void {
    try {
        const saved = localStorage?.getItem('ghostops-locale');
        if (saved && saved in locales) {
            setLocale(saved);
        }
    } catch {}
}

export function t(key: string, params?: Record<string, string | number>): string {
    const trans = get(translations);
    let text = (trans as Record<string, string>)[key] ?? key;
    if (params) {
        for (const [k, v] of Object.entries(params)) {
            text = text.replace(`{${k}}`, String(v));
        }
    }
    return text;
}

// Reactive derived store for use in Svelte components
export const tt = derived(translations, ($translations) => {
    return (key: string, params?: Record<string, string | number>): string => {
        let text = ($translations as Record<string, string>)[key] ?? key;
        if (params) {
            for (const [k, v] of Object.entries(params)) {
                text = text.replace(`{${k}}`, String(v));
            }
        }
        return text;
    };
});
