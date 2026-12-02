# Tomotask

Lista de tarefas presa na área de trabalho + um pet que anda pela tela (sempre
visível) e, de tempos em tempos, lembra da **primeira tarefa pendente** da lista.
Tudo em pixel art: o pet, o balão de fala e a lista.

Windows 10/11 · Tauri 2 (Rust + TypeScript/Vite).

## Rodando

```powershell
npm install
npm run tauri dev      # desenvolvimento
npm run tauri build    # instalador em src-tauri/target/release/bundle/nsis
```

Requisitos: Node, Rust (rustup) e Visual Studio Build Tools com "C++ para desktop".

A primeira compilação do Rust demora alguns minutos; as seguintes são rápidas.
O app não abre uma janela comum: aparece a lista na área de trabalho, o pet em
cima da barra de tarefas e um ícone na bandeja. Para ver o balão sem esperar o
intervalo, use **Lembrar agora** na bandeja; para fechar, **Sair**.

## Como usar

- **Objetivos do dia** (canto superior direito): Enter adiciona, duplo clique
  edita, a alça de pontinhos à esquerda arrasta para reordenar. A ordem é a
  prioridade; a primeira pendente é a que o pet lembra. O cabeçalho arrasta a
  janela e o canto inferior direito a redimensiona.
- **Pet**: anda, senta e cochila em cima da barra de tarefas. Dorme se você ficar
  3 min sem mexer no PC e some sozinho quando há um app em tela cheia. Dá para
  pegá-lo com o mouse e arremessá-lo.
- **Bandeja** (ícone perto do relógio): Lembrar agora, Pausar lembretes,
  Esconder o pet, Sair.
- Dados em `%APPDATA%\com.tomotask.app\data.json`. Quem usava a versão com o
  nome antigo (PettyTask) tem os dados copiados de `com.pettytask.app` na
  primeira execução; a pasta antiga fica como backup.

## Estrutura

```
src-tauri/src/
  lib.rs       setup: janelas, widget preso no desktop, bandeja
  pet.rs       motor do pet: loop de 25 ticks/s, estados, física, lembretes
  win.rs       chamadas Win32 (área útil, mouse, tela cheia, z-order)
  store.rs     tarefas + configurações (JSON)
  commands.rs  comandos chamados pelo widget
src/
  widget.ts/.css  lista de tarefas
  pet.ts          só desenha o frame que o Rust manda
  bubble.ts       balão de fala (o visual fica em bubble.html)
  pixel.css       base pixel art do widget e do balão: fonte e moldura
public/pet/    sheet.png (spritesheet) + pet.json (animações e comportamentos)
public/fonts/  Pixelify Sans, fonte pixel do widget e do balão (licença SIL OFL)
scripts/gen-placeholder.mjs   gera o pet placeholder
```

## Trocando o pet

O placeholder é gerado por `npm run sprite`. Para usar outro personagem:

1. Substitua `public/pet/sheet.png`: frames lado a lado, todos do mesmo tamanho,
   **olhando para a esquerda**, com os pés na base do frame.
2. Ajuste `public/pet/pet.json`:
   - `frameWidth`/`frameHeight`: tamanho de cada frame;
   - `actions`: sequências de poses (`frame`, `ticks` (1 tick = 40 ms) e `speed`, em px do sprite por tick);
   - `behaviors`: sorteio por peso (`weight`) com duração em ticks;
   - `physics`: `gravity`, `airResistance`, `bounce` (nas bordas da tela),
     `hop` (pulinho antes de falar), `floorBounce`/`bounceMinSpeed` (quique no
     chão), `groundFriction` (deslize ao cair de lado) e `squash` (quanto
     amassa no impacto);
   - `speech`: as falas por situação (`remind.gentle/normal/insistent`,
     `welcomeBack`, `newTop`, `done`, `allDone`, `empty`).
3. `scale` no pet.json define o tamanho na tela (2 = cada px do sprite vira
   2 px). A janela `pet` em `src-tauri/tauri.conf.json` (hoje 160×80) é só uma
   moldura transparente em volta do sprite: precisa ser maior que
   `frameWidth × scale` por `frameHeight × scale`, com folga para o pet
   amassar e esticar. O Windows não deixa janelas com menos de ~136 px de
   largura; se a janela ficasse do tamanho exato do sprite, ele sairia esticado.

As actions `stand`, `walk`, `run`, `jump`, `sit`, `sleep`, `talk`, `dragged` e
`fall` são usadas pelo código e precisam existir.

## Como o pet lembra

- O intervalo escolhido no widget é uma **média**: cada lembrete sai entre 75% e 125% dele.
- Na hora de lembrar, ele **espera uma pausa sua**: 1,5 s sem digitar nem mexer
  o mouse, ou no máximo 2 min.
- Antes de falar ele mostra um "!", corre até perto do cursor, dá um pulinho e
  fala olhando para você. O texto aparece letra por letra e fica na tela por um
  tempo proporcional ao tamanho.
- O tom sobe se a mesma tarefa continua parada: gentil → normal → insistente.
- Ele também reage: dá **boas-vindas** quando você volta depois de um tempo fora,
  **comemora** quando a primeira tarefa é concluída (e anuncia a próxima) e
  **comenta** quando a prioridade muda.

Arquitetura inspirada no [shimeji-ee](https://github.com/gil/shimeji-ee)
(behavior/action, loop de 40 ms, ancoragem pelos pés), sem reaproveitar
código ou imagens dele.
