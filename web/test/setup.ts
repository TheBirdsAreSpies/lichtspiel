// Run before every test file (vite.config.ts): what a test mounted is taken down after it, so it cannot answer
// to what a later test changes (the language, the address, the made-up server).
import { enableAutoUnmount } from '@vue/test-utils';
import { afterEach } from 'vitest';

enableAutoUnmount(afterEach);
