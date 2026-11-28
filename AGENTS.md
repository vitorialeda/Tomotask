# AGENTS.md

Regras para agentes de IA (e pessoas) que mexem neste repositório.
Visão geral do app, estrutura de pastas e como trocar o pet: ver [README.md](README.md).

## Projeto em uma linha

Tomotask: lista de tarefas presa na área de trabalho + pet que lembra da
primeira tarefa pendente. Tauri 2 (Rust no backend, TypeScript/Vite sem
framework no frontend). Só Windows 10/11.

## Idioma

- Código (nomes de variáveis, funções, tipos): **inglês**.
- Comentários, doc comments, textos da interface, falas do pet, README e
  mensagens de commit: **português do Brasil**.

## Convenção de commits

Seguimos [Conventional Commits](https://www.conventionalcommits.org/pt-br/),
com descrição em português:

```
<tipo>(<escopo opcional>): <descrição>

<corpo opcional: o porquê da mudança>
```

**Tipos**

| Tipo       | Quando usar                                              |
| ---------- | -------------------------------------------------------- |
| `feat`     | funcionalidade nova para quem usa o app                  |
| `fix`      | correção de bug                                          |
| `refactor` | muda o código sem mudar o comportamento                  |
| `perf`     | melhora de desempenho                                    |
| `style`    | visual/CSS do app, ou formatação de código               |
| `docs`     | README, AGENTS.md, comentários                           |
| `build`    | dependências, `Cargo.toml`, `package.json`, `tauri.conf.json`, instalador |
| `chore`    | manutenção que não se encaixa acima (renomear, limpar)   |
| `test`     | testes                                                   |

**Escopos** (opcionais, use o que mais se aplica):
`widget`, `pet`, `bubble`, `tray`, `store`, `win`, `sprite`, `build`.

**Regras**

- Descrição no imperativo, minúscula, sem ponto final, até ~72 caracteres:
  `adiciona atalho para concluir tarefa`, não `Adicionado atalho.`
- Um assunto por commit. Renomear e mudar comportamento são commits separados.
- O corpo explica o **porquê**, não repete o diff.
- Mudança que quebra algo para quem já usa (formato do `data.json`, identifier
  do app, nome de action obrigatória do pet): `!` depois do tipo/escopo e um
  rodapé `BREAKING CHANGE: ...` explicando a migração.

**Exemplos**

```
feat(pet): reage quando todas as tarefas são concluídas
fix(widget): mantém a ordem ao editar tarefa com duplo clique
refactor(store): extrai migração do nome antigo para função própria
build: atualiza tauri para 2.12
chore!: renomeia o app de PettyTask para Tomotask

BREAKING CHANGE: os dados mudam de %APPDATA%\com.pettytask.app para
%APPDATA%\com.tomotask.app. A primeira execução copia o data.json antigo.
```

## Git

- Não faça commit nem push sem pedido explícito.
- Não use `--no-verify` nem reescreva histórico já publicado (`push --force`,
  `rebase` em `main`).
- Nunca commite `src-tauri/target/`, `dist/`, `node_modules/` nem arquivos com
  dados pessoais (por exemplo um `data.json` copiado do `%APPDATA%`).

## Antes de dizer que terminou

Rode e confira que passam sem erro nem warning novo:

```powershell
npx tsc --noEmit                 # tipos do frontend
cd src-tauri; cargo check        # backend
cd src-tauri; cargo clippy       # quando mexer em Rust
```

Mudança visual ou de comportamento do pet: rode `npm run tauri dev` e veja
funcionando. Se não deu para testar, diga isso.

## Regras do código

**Rust ↔ TypeScript**

- Structs serializadas usam `#[serde(rename_all = "camelCase")]`. Ao mudar
  `Task`, `Settings` ou `Data` em `store.rs`, atualize `src/types.ts` no mesmo
  commit.
- Campos novos em `Settings`/`Data` precisam de valor padrão (`#[serde(default)]`)
  para que o `data.json` de quem já usa o app continue carregando.
- Comando novo: função `#[tauri::command]` em `commands.rs`, registrada em
  `generate_handler!` no `lib.rs`. Mudanças nos dados passam por `mutate()`,
  que grava e emite `data-changed` para todas as janelas.
- Erros de comando voltam como `Result<T, String>`; nada de `unwrap()` em
  caminho que o usuário pode alcançar.

**Pet**

- A lógica fica no Rust (`pet.rs`); `src/pet.ts` só desenha. Não mova estado
  ou física para o frontend.
- Comportamento configurável (falas, física, animações) vai em
  `public/pet/pet.json`, não fixo no código.
- As actions `stand`, `walk`, `run`, `jump`, `sit`, `sleep`, `talk`, `dragged`
  e `fall` são obrigatórias; não renomeie nem remova.

**Windows**

- Chamadas Win32 ficam isoladas em `win.rs`.
- Não mude o `identifier` em `tauri.conf.json` sem migrar a pasta de dados
  (veja `migrate_old_name` em `store.rs`).

**Frontend**

- TypeScript `strict`, sem framework e sem dependência nova sem necessidade.
- Uma página HTML por janela (`widget`, `pet`, `bubble`); se criar janela nova,
  registre em `vite.config.ts`, `tauri.conf.json` e `capabilities/default.json`.

## Documentação

Mudou atalho, comportamento visível, formato do `pet.json` ou estrutura de
pastas? Atualize o README no mesmo commit.
