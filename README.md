<img src="src-tauri/icons/icon.svg" width="96" alt="">

# Sintron

Player de Spotify para Windows com equalizador próprio, feito para uso pessoal. Toca sem o aplicativo oficial e
passa o som por um processador de áudio (CamillaDSP) antes de chegar aos fones.

**Não é um produto do Spotify**, nem tem ligação com a empresa. Tocar pelo próprio Sintron exige conta Premium.
Sem ela, o aplicativo oficial toca e o Sintron equaliza e controla.

![Tela inicial com artistas, tocadas recentemente e mais ouvidas](docs/prints/inicio.png)

| Equalizador | Visualizador |
|---|---|
| ![Curva do equalizador com quatro bandas](docs/prints/equalizador.png) | ![Visualizador aberto na cena Reator](docs/prints/visualizador.png) |

Com o tema adaptativo, o app pega as cores da capa que está tocando:

![Playlist com o app em roxo, a cor da capa](docs/prints/tema-adaptativo.png)

<sub>Músicas, artistas e capas das imagens são inventados.</sub>

## O que faz

- **Navegação:** busca, curtidas, playlists, álbuns, artistas e fila.
- **Equalizador paramétrico** com curva arrastável, correção de fone (arquivos do AutoEq), presets e limiter.
- **Efeitos:** crossfeed para fones, Ambiophonic R.A.C.E. para caixas, loudness, balanço, mono, atraso e fase.
- **Dispositivo Connect:** aparece como "Sintron" no celular.
- **Windows:** teclas de mídia, bandeja (fechar a janela não para a música), atalhos globais e abrir com o Windows.
- **Visualizador** opcional, com quatro cenas: Reator, Buraco negro, Horizonte e Núcleo.
- **Temas** escuro, OLED e claro, com opção de seguir as cores da capa.

Atalhos: Espaço toca/pausa, Ctrl+K busca, Alt+← volta. Os globais ficam em Configurações, desligados por padrão.

## Como funciona

```
Sintron (Tauri + Vue) ── controla ──► Edge invisível (Spotify Web Playback SDK)
                                           │ som
                                           ▼
                        VB-CABLE ──► CamillaDSP ──► fones ou caixas
```

O áudio do Spotify é protegido e não chega ao código do app, por isso o cabo virtual no meio.

## Para rodar

1. Windows 10/11 com Microsoft Edge. O equalizador precisa do [VB-CABLE](https://vb-audio.com/Cable/), da VB-Audio (gratuito,
   mantido por doações): o Sintron baixa e abre o instalador. Sem ele a música toca, mas sem os efeitos.
2. Um app no [painel de desenvolvedor do Spotify](https://developer.spotify.com/dashboard), com o redirect URI
   `http://127.0.0.1:8888/callback`. Na primeira abertura o Sintron mostra o passo a passo e pega o Client ID copiado.
3. O executável do [CamillaDSP 4.1.3](https://github.com/HEnquist/camilladsp/releases/tag/v4.1.3) em
   `src-tauri/binaries/camilladsp-x86_64-pc-windows-msvc.exe`.
4. Rust (MSVC) e Node.js. Depois:

   ```
   npm install
   npm run tauri build -- --no-bundle
   ```

   O programa sai em `src-tauri/target/release/sintron.exe`.

Enquanto o Sintron está aberto, o som de todo o **Microsoft Edge** passa pelo cabo e pelo equalizador, porque o Windows guarda a
saída por programa. Ao fechar, ele volta para a saída padrão.

## Limites

- Qualidade: AAC 256 kbps, o máximo do Web Playback SDK. Sem download nem gravação.
- O login vence a cada 6 meses (regra do Spotify).

Decisões, medições e pendências ficam no [PLANO.md](PLANO.md).
