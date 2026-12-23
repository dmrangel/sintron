import { reactive } from "vue";
import type { SearchKind, SearchResult } from "../library";

// Fica fora do componente para a busca continuar lá ao voltar de um álbum.
export const search = reactive<{ q: string; tab: SearchKind; result: SearchResult | null }>({ q: "", tab: "track", result: null });
