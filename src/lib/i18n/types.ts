// Type definitions for locale keys — auto-generated from en.json structure
// Import en.json to derive the key type
import type en from './locales/en.json';

export type LocaleKey = keyof typeof en;
export type LocaleData = Record<LocaleKey, string>;
export type TranslateFn = (key: string, params?: Record<string, string | number>) => string;
