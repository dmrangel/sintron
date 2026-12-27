import type { Preset } from "../src/dsp";
import plano from "./preset.json";

/** Preset plano como o programa manda: preset.json é gerado e conferido por `preset_igual_ao_da_tela` (dsp_commands.rs). */
export const presetPlano = (): Preset => JSON.parse(JSON.stringify(plano));
