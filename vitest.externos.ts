// Testes que baixam material oficial da internet: ficam fora do `npm test`.
import { defineConfig } from "vitest/config";

export default defineConfig({ test: { environment: "node", include: ["tests/externos/*.test.ts"], testTimeout: 30_000 } });
