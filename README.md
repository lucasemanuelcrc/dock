# Dock

Uma ilha no topo da tela do Windows que mostra quando o Claude Code precisa de você: perguntas, permissões e
avisos de término, com o projeto de onde vieram.

Um produto Prumo.

Clique na pílula (ou abra o programa de novo) para ver o painel. Um clique fora dele fecha. Clicar num aviso traz o app do Claude para a frente:

- **Claude:** avisos, perguntas e permissões.
- **Stash:** o que vence hoje e uma caixa para anotar uma frase.
- **Wallet:** cobranças dos próximos 5 dias.
- **stack_:** próximo passo e onde você parou.
- **Ajustes:** posição (em cima, embaixo, esquerda, direita ou móvel, com trava), som e abrir com o Windows.

Stash, Wallet e stack_ usam a mesma conta dos três. Para isso, crie um .env.local com VITE_SUPABASE_URL e
VITE_SUPABASE_KEY (a chave pública do projeto).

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
npm test
cargo test --manifest-path src-tauri/Cargo.toml
```

## Instalar

```powershell
npm run tauri build -- --no-bundle
node scripts/instalar.mjs            # mostra o que mudaria no settings.json
node scripts/instalar.mjs --aplicar  # grava, guardando uma cópia do anterior
```
