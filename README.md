<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="logo/dock-claro.svg">
    <img src="logo/dock.svg" alt="Dock" width="260">
  </picture>
</p>

# Dock

Uma ilha no topo da tela do Windows que mostra quando o Claude Code precisa de você: perguntas, permissões e
avisos de término, com o projeto de onde vieram.

Clique na pílula (ou abra o programa de novo) para ver o painel. Um clique fora dele fecha. Clicar num aviso traz o app do Claude para a frente:

- **Claude:** avisos, perguntas e permissões.
- **Arquivos:** arraste um arquivo até a ilha para guardar e arraste de lá para onde quiser. Guarda o caminho, não uma cópia.
- **Copiados:** os últimos 20 textos copiados, só na memória.
Para apagar um item, arraste a linha para o lado ou use o ✕. A lixeira apaga tudo da aba, com desfazer.

Com o app do Claude na frente o Dock fica quieto: nada abre, e perguntas e permissões aparecem direto no Claude.

- **Ajustes:** posição (em cima, embaixo, esquerda, direita ou móvel, com trava), histórico de cópias, som e abrir com o Windows.

## Como se comporta

- Só o seu clique aprova. Sem clique em 30 segundos, o pedido volta para o Claude.
- Enquanto o pedido está na ilha, o app do Claude não o mostra. "Responder no app" libera na hora.
- Com o Dock fechado, o Claude pergunta normalmente.
- O aviso de término traz o começo da resposta. Um som curto toca quando há algo para você; dá para desligar no
  ícone perto do relógio.
- O canal é local (named pipe) e os dois lados provam que conhecem o segredo em `%USERPROFILE%\.dock\secret`.
  Um programa rodando com o seu usuário consegue ler esse arquivo.

## Desenvolver

Precisa de Node, Rust e Visual Studio Build Tools (C++).

```powershell
npm install
npm run tauri dev
cargo test --manifest-path src-tauri/Cargo.toml
```

## Instalar

Gere o instalador e abra o arquivo que aparece em `src-tauri/target/release/bundle/nsis/`:

```powershell
npm run tauri build
```

Depois, no Dock, abra **Ajustes → Conectar ao Claude**. Ele mostra o que vai mudar no `settings.json` e só grava
com a sua confirmação. Desinstalar o Dock também o desconecta.
