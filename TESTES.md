# O que é testado

Cada parte do Sintron, o que se confere nela e onde. `tests/lista.test.ts` falha se um arquivo novo ficar fora desta lista ou se um
teste citado deixar de existir. Todo erro encontrado ganha um teste que falharia com ele, no mesmo commit da correção.

## Como rodar

| Comando | O que cobre | Quando |
|---|---|---|
| `npm test` | Telas, com um programa de mentira por trás | Antes de cada commit |
| `npm run typecheck` | Tipos da tela | Antes de cada commit |
| `cargo test` (em `src-tauri`) | Parte interna, efeitos medidos e configs aceitas pelo CamillaDSP | Antes de cada commit |
| `cargo test real_tests -- --ignored` | Som calculado pelo CamillaDSP de verdade, sem tocar nada. Baixa correções do AutoEQ | Ao mexer no DSP |
| `npm run test:externos` | Endereços e limites da API contra a descrição oficial do Spotify | Ao mexer na Web API, e de tempos em tempos |
| `cargo test leituras_nao_acumulam -- --ignored`, `cargo test leituras_antigas -- --ignored` e `cargo test programa_aberto_depois -- --ignored` | Memória das leituras do modo sem Premium, e programa que abre depois do Sintron. Um comando de cada vez | Ao mexer em `appmode.rs` |
| `cargo test som_vai_para_o_cabo -- --ignored` | Troca de saída do Windows, só no processo do teste | Ao mexer em `route.rs` |
| `cargo test --release som_de_verdade -- --ignored` | Som passando pelo cabo e pelos efeitos ao vivo (Sintron fechado) | Ao mexer em `stage.rs` |
| `spikes/fase0/sdk/player_window_test.py` | Janela do player, queda e volta (Sintron fechado; também com `--troca` e `--midia`) | Ao mexer em `player.rs` |

Material pronto de outros projetos: a descrição da API publicada pelo Spotify e as correções do AutoEQ (MIT), com a curva que ele calculou.

## Telas

| Arquivos | O que é conferido | Testes |
|---|---|---|
| `src/App.vue` `src/main.ts` | Entrada, voltar, atalhos (Espaço, Ctrl+K, Alt+←), sessão vencida, modo sem Premium | `app.test.ts` `sempremium.test.ts` `entrada.test.ts` |
| `src/components/SetupCard.vue` `src/components/CableInstall.vue` | Client ID copiado entra sozinho, trocar com o login esperando, instalar o cabo ou recusar | `entrada.test.ts` `sempremium.test.ts` |
| `src/components/PlayerBar.vue` `src/player.ts` | Cada botão manda o comando certo, progresso, volume, aleatório, DJ, player que caiu | `app.test.ts` `dj.test.ts` `aleatorio.test.ts` `sempremium.test.ts` |
| `src/components/ProfileMenu.vue` `src/components/PlayerLog.vue` | Nome, sair da conta, registro do player | `app.test.ts` |
| `src/components/OutputMenu.vue` | Lista e troca de saída, fone desconectado, parar de consultar ao fechar | `saida.test.ts` `entrada.test.ts` |
| `src/components/DesktopSettings.vue` `src/desktop.ts` | Gravar, recusar e tirar atalhos; opções do Windows | `windows.test.ts` |
| `src/components/EqPage.vue` `src/dsp.ts` | Todo controle muda o som, presets vão e voltam, nome do AutoEQ, avisos, Zerar | `equalizador.test.ts` `efeitos.test.ts` `entrada.test.ts` |
| `src/components/EqCurve.vue` `src/response.ts` | A curva desenhada é a do filtro; duplo clique, arraste e teclado | `curva.test.ts` `equalizador.test.ts` |
| `src/components/SpatialEffects.vue` `src/components/ToneEffects.vue` `src/components/MasterEffects.vue` `src/components/OtherEffects.vue` | Todo controle age, um efeito espacial por vez, sons prontos, loudness | `equalizador.test.ts` `efeitos.test.ts` `registro.test.ts` |
| `src/components/TrackList.vue` `src/components/LikeButton.vue` `src/library.ts` | Tocar, curtir, filtrar, páginas, versões da mesma música, clique duplo | `listas.test.ts` `likes.test.ts` `artista.test.ts` |
| `src/components/CardGrid.vue` `src/components/FilterInput.vue` `src/components/LoadMore.vue` | Abrir, tocar, salvar, buscar dentro, carregar mais | `telas.test.ts` `listas.test.ts` `artista.test.ts` |
| `src/pages/HomePage.vue` `src/pages/SearchPage.vue` `src/pages/searchState.ts` `src/pages/GridPage.vue` `src/pages/SettingsPage.vue` `src/theme.ts` | Um bloco que falha não esconde os outros, busca atrasada não troca a atual, temas, link | `telas.test.ts` `app.test.ts` |
| `src/pages/CollectionPage.vue` `src/pages/ArtistPage.vue` `src/pages/ArtistSongsPage.vue` | Tocar pela lista inteira, principais músicas sem homônimos, discografia sem repetir | `listas.test.ts` `artista.test.ts` `likes.test.ts` |
| `src/pages/QueuePage.vue` `src/queue.ts` | Mover, arrastar, tocar da fila, DJ | `listas.test.ts` `dj.test.ts` |
| `src/copies.ts` | Sem cota, abre o que já foi visto; sair apaga | `copias.test.ts` |
| `src/smart.ts` | Ordem sem repetir artista, até 100, ligar e desligar | `aleatorio.test.ts` |
| `src/components/VisualizerPanel.vue` `src/visualizer.ts` `src/light.ts` `src/adaptive.ts` | Abrir e fechar, cenas sem número inválido, cores da capa sempre legíveis | `visualizador.test.ts` |
| `src/report.ts` | Erros da tela vão para o registro, com limite | `registro.test.ts` |
| `src/components/Icon.vue` | Só desenhos | Sem teste: não tem comportamento |

## Parte interna

| Arquivos | O que é conferido | Testes |
|---|---|---|
| `src-tauri/src/main.rs` `src-tauri/src/commands.rs` | Todo pedido e aviso da tela existe no programa, com os mesmos argumentos | `contrato.test.ts` |
| `src-tauri/src/config.rs` | Arquivo estragado é guardado, versões antigas abrem | `arquivo_estragado_fica_guardado` `config_antiga_continua_valendo` `migracao_nao_sobrescreve` |
| `src-tauri/src/spotify.rs` | Espera do 429, cota, links, login repetido, sair durante a renovação | `espera_do_429` `cota_conta_por_item` `espera_vale_para_o_endpoint_todo` `links_e_uris` `login_novo_encerra_o_que_esta_esperando` `renovacao_atrasada_nao_desfaz_o_sair` `reconhece_o_client_id_copiado` |
| `src-tauri/src/library.rs` | Respostas do Spotify viram listas; endereços e limites existem no nosso nível | `faixa` `musicas_do_artista_em_coletanea` `paginas` `playlist_usa_items_total` `perfil_e_dono_da_playlist` `ids` `externos/spotify.test.ts` |
| `src-tauri/src/player.rs` `src-tauri/player/player.html` | Widevine, opções do Edge, quedas, reconexão, conta sem Premium, outro aparelho | `player_sumido_tem_mensagem_clara` `widevine_baixado_e_bloqueado` `flags_do_edge` `volume_fora_do_cabo_e_o_do_player` `troca_de_processo_nao_e_queda` `quedas` `dj.test.ts` |
| `src-tauri/src/procjob.rs` | Nada fica aberto depois do Sintron | `filho_e_neto_fecham_junto` |
| `src-tauri/src/route.rs` `src-tauri/src/cable.rs` | Som no cabo e devolvido, mesmo na próxima abertura; instalador assinado | `som_vai_para_o_cabo` `so_abre_instalador_assinado_pelo_autor` `pacote_do_cabo` |
| `src-tauri/src/appmode.rs` | Só o Spotify é controlado, estado no formato da tela, sem a capa, leituras sem acumular memória, programa que abre depois | `so_o_aplicativo_do_spotify` `estado_no_formato_da_tela` `estado_nao_leva_a_capa` `spotify_aberto` `leituras_nao_acumulam_memoria` `leituras_antigas_nao_reagem_a_musica` `programa_aberto_depois_aparece` |
| `src-tauri/src/desktop.rs` | Bandeja, teclas de mídia, atalhos | `sem_musica` `posicao_corre_so_tocando` `so_avisa_o_windows_quando_muda` `dica_cabe_no_limite_do_windows` `teclas_de_midia` `atalhos_padrao_valem_e_vem_desligados` |
| `src-tauri/src/logbook.rs` | Sem dados pessoais, tamanho limitado, travamentos, memória | `registro_sem_dados_pessoais` `registro_nao_cresce_sem_limite` `sem_poder_girar_o_arquivo_continua_registrando` `travamento_avisa_uma_vez_e_diz_quando_volta` `mede_a_propria_memoria` |
| `src-tauri/src/vis.rs` | Cada tom acende a faixa dele, silêncio apaga | `cada_tom_acende_a_faixa_dele` `silencio_fica_apagado` `escuta_o_cabo` |

## Som

| Arquivos | O que é conferido | Testes |
|---|---|---|
| `src-tauri/src/dsp/mod.rs` `src-tauri/src/dsp/output.rs` | CamillaDSP travado não prende o app, saída e taxa certas, fone que sai e volta | `camilladsp_travado_nao_prende_o_app` `config_segue_a_saida_em_uso` `config_segue_a_taxa_do_cabo` `dsp_ligado_por_padrao` `efeito_ao_vivo` `fone_sai_e_volta` `escolha_vale_mais_que_a_padrao` `nunca_no_cabo` `saidas_desta_maquina` |
| `src-tauri/src/dsp/preset.rs` `src-tauri/src/dsp_commands.rs` | AutoEQ, conversão, filtros impossíveis ficam de fora, nomes de presets | `autoeq` `conversao` `eq_so_no_centro_ou_nas_laterais` `filtro_fora_do_alcance_fica_de_fora` `camilladsp_aceita` `nome_do_preset_e_o_do_arquivo` `preset_igual_ao_da_tela` |
| `src-tauri/src/dsp/extras.rs` `src-tauri/src/dsp/spatial.rs` | Volume, balanço, loudness, R.A.C.E., crossfeed | `volume` `balanco` `loudness_age_no_volume_normal` `race_converge_e_cancela` `race_separa_os_lados_em_cada_preset` `crossfeed_ganhos_normalizados` |
| `src-tauri/src/dsp/real_tests.rs` | O som que sai do CamillaDSP de verdade é o pedido, e a correção do AutoEQ é a publicada por ele | `canais_de_verdade` `equalizador_de_verdade` `protecao_loudness_e_crossfeed_de_verdade` `autoeq_publicado_de_verdade` `valor_fora_do_alcance_nao_derruba_o_som_de_verdade` |
| `src-tauri/src/dsp/fx/mod.rs` `src-tauri/src/dsp/fx/blocks.rs` `src-tauri/src/dsp/fx/pitch.rs` `src-tauri/src/dsp/fx/tests.rs` | Cada efeito muda o som, dá para ouvir, não explode, não estala, não muda o volume e não pesa em silêncio | `neutro_nao_muda_nada` `cada_efeito_muda_o_som_sem_explodir` `silencio_continua_silencio` `tudo_junto_nao_explode` `tom_muda_a_nota_e_nao_o_volume` `afinacao_432_nao_mexe_nas_batidas` `saturacao_deixa_o_som_baixo_em_paz` `largura_zero_vira_mono_e_grave_fica_no_centro` `auto_gain_aproxima_musicas_de_volumes_diferentes` `orbita_anda_de_um_ouvido_ao_outro` `trocar_efeitos_nao_estala` `preset_antigo_abre_com_os_efeitos_desligados` `velocidade` `efeito_espacial_nao_muda_o_volume` `race_ao_vivo_igual_ao_calculado` `saturacao_nao_cresce_com_o_reforco_de_graves` `da_para_ouvir` `silencio_nao_gasta_mais_que_musica` |
| `src-tauri/src/dsp/fx/limit.rs` | Nada corta a onda nem balança o volume | `segura_o_pico_e_nao_toca_no_resto` `equalizador_reforcado_nao_corta_a_onda` `nada_corta_a_onda_nem_balanca_o_volume` `baixar_o_volume_solta_a_reducao` |
| `src-tauri/src/dsp/fx/stage.rs` | Som atrasado é descartado, prioridade, erro que some quando a captura volta | `som_atrasado_e_descartado` `preamplificacao_passa_pelo_limiter_em_qualquer_volume` `thread_do_som_tem_prioridade` `erro_da_captura_some_quando_ela_volta` `som_de_verdade` |

## O que nenhum teste cobre

Só com o app aberto ou de ouvido:

- Tocar músicas pelo Spotify de verdade (login, licença, cota).
- Mais de 2 horas seguidas de uso.
- Se um efeito agrada: os testes medem, não julgam.
- Porta 8891 ocupada por outro programa ao abrir.
- O cabo removido com o Sintron tocando.
- Spotify fechado antes do Sintron, no modo sem Premium: ele só recupera a saída na próxima vez que os dois estiverem abertos.
