/// <reference types="vite/client" />

// The kit's toast reads this, and Vite replaces it at build time.
declare const process: { env: { NODE_ENV: string } }
