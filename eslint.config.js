// ESLint flat configuration for the TypeScript workspace.
//
// Only the browser code, the tests and the Node scripts are linted; the Rust
// crate has Clippy instead.
import js from '@eslint/js';
import tseslint from 'typescript-eslint';
import react from 'eslint-plugin-react';
import hooks from 'eslint-plugin-react-hooks';
import globals from 'globals';

export default tseslint.config(
  {
    ignores: [
      'dist/**',
      'node_modules/**',
      'playwright-report/**',
      'test-results/**',
      'web/src/generated/**',
    ],
  },
  js.configs.recommended,
  ...tseslint.configs.recommended,
  {
    files: ['web/**/*.{ts,tsx}'],
    languageOptions: {
      globals: { ...globals.browser, ...globals.es2022 },
      parserOptions: { ecmaFeatures: { jsx: true } },
    },
    plugins: { react, 'react-hooks': hooks },
    settings: { react: { version: 'detect' } },
    rules: {
      ...react.configs.recommended.rules,
      ...hooks.configs.recommended.rules,
      // React 19 + the automatic JSX runtime: no React import is required.
      'react/react-in-jsx-scope': 'off',
      // Props are typed with TypeScript, not PropTypes.
      'react/prop-types': 'off',
      '@typescript-eslint/no-unused-vars': ['error', { argsIgnorePattern: '^_' }],
    },
  },
  {
    files: ['web/tests/**/*.ts', 'scripts/**/*.mjs', '*.config.ts'],
    languageOptions: { globals: { ...globals.node } },
  },
);
