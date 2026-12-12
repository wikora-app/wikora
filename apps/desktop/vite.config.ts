import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";

// Porta fixa: o Tauri abre a janela apontando para este endereço em modo de desenvolvimento.
export default defineConfig({
  plugins: [react(), tailwindcss()],
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  envPrefix: ["VITE_", "TAURI_"],
  // O editor (CodeMirror) é grande; num app desktop isso não pesa.
  build: { target: "es2022", sourcemap: false, chunkSizeWarningLimit: 1500 },
});
