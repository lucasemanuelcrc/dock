# Dock

Uma ilha no topo da tela do Windows que mostra quando o Claude Code precisa de você: perguntas, permissões e
avisos de término, com o projeto de onde vieram.

Um produto Prumo.

## Como se comporta

- Só o seu clique aprova. Sem clique em 30 segundos, o pedido volta para o Claude.
- Enquanto o pedido está na ilha, o app do Claude não o mostra. "Responder no app" libera na hora.
- Com o Dock fechado, o Claude pergunta normalmente.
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

```powershell
npm run tauri build -- --no-bundle
node scripts/instalar.mjs            # mostra o que mudaria no settings.json
node scripts/instalar.mjs --aplicar  # grava, guardando uma cópia do anterior
```
