# Hush em português, inglês e espanhol

## Intenção

O Hush está público no GitHub e no Docker Hub. Hoje todo texto está em português,
escrito direto no código. A ideia é que gente de fora do Brasil consiga usar:
o Hush inteiro passa a existir em português (pt), inglês (en) e espanhol (es).

## Decidido com o usuário

- **O idioma vale para a instalação inteira** (opção B), não por navegador.
  Fica em Configurações e muda para todo mundo.
- Tudo que a pessoa vê muda de idioma: painel, mensagens de erro, Categorias, janelas
  da bandeja do Windows.
- Nomes das listas padrão continuam como estão (são nomes próprios).
- README: inglês vira o principal (`README.md`), português vai para `README.pt-BR.md`,
  com link entre os dois. Sem README em espanhol.
- Publicar como 0.4.0 só quando o usuário pedir.

## Objetivos

1. Um ajuste "Idioma" (Português, English, Español) numa aba nova **Geral**, a primeira
   de Configurações (decisão minha). Salva na hora, como o switch da IA, sem depender
   do botão Salvar.
2. Primeiro acesso: a tela de criar o acesso mostra um seletor de idioma, já marcado
   no idioma do navegador (pt, en ou es; qualquer outro vira en). Ao abrir essa tela
   numa instalação sem idioma salvo, o painel grava o idioma do navegador.
3. Instalações que já existem (já têm usuário) ficam em português, sem a pessoa fazer nada.
4. Datas, horas e números seguem o idioma (pt-BR, en-US, es-ES).
5. Gasto da IA: em português mostra R$ (com a cotação, como hoje); em inglês e
   espanhol mostra US$, sem cotação.
6. O motivo que a IA escreve para cada domínio vem no idioma da instalação.
7. A linha do log com o código de primeiro acesso traz "Código / Code" para o
   `grep Código` (README pt) e `grep Code` (README en) funcionarem.

## Fora do escopo (não-objetivos)

- Idioma por navegador ou por usuário.
- Traduzir o resto do log do servidor (continua em português).
- Traduzir textos já gravados no banco, como o último erro de atualização de uma lista
  (fica no idioma em que aconteceu).
- Traduzir nomes de listas, mesmo os que têm português no nome
  ("HaGeZi NSFW (Conteúdo Adulto)", "HaGeZi Bypass (Impede que burlem DNS!)").
- Um quarto idioma. Mas o formato não pode impedir de somar um depois.

## Antifalhas (o que tornaria isso um fracasso mesmo funcionando)

- Um texto que esqueceu de ser traduzido e aparece em português no meio da tela em inglês.
  Por isso o formato obriga os três idiomas em cada texto (não compila sem eles).
- Instalações atuais (NAS do usuário) abrindo em inglês depois de atualizar.
- Tradução robótica. Inglês e espanhol seguem o mesmo estilo do português: frases
  curtas, sem jargão, sem travessão.

## Abordagens consideradas

1. **Dicionário por chave** (`t('settings.save')` + um arquivo JSON por idioma).
   É o padrão de bibliotecas como i18next. Custa inventar ~800 chaves, e um texto
   esquecido num dos arquivos só aparece na tela.
2. **Os três textos lado a lado, no lugar onde o texto aparece**
   (`t('Salvar', 'Save', 'Guardar')`). Sem chaves; o compilador (TypeScript e Rust)
   recusa um texto sem os três idiomas; quem lê o código vê o contexto. Para um quarto
   idioma, mudaria a assinatura e o compilador apontaria cada lugar.
3. **Servidor manda códigos, painel traduz tudo.** Mais limpo em teoria, mas cada erro
   com detalhe (nome do domínio, número) vira código + parâmetros, e a bandeja do Windows
   precisaria do próprio catálogo de qualquer jeito.

**Escolhida: 2**, decisão minha (o usuário deixou o como comigo). Como o idioma é um só
por instalação, o servidor sabe o idioma e pode responder já traduzido, então não precisa
de códigos.

## Como fica

### Servidor (Rust)

- Novo módulo `i18n`: `enum Lang { Pt, En, Es }`, idioma atual num estático global
  (um processo = uma instalação), lido do setting `language` na partida e trocado quando
  o ajuste muda.
- Macro/função `tr("pt", "en", "es")` que devolve o texto do idioma atual; com `format!`
  para textos com valores.
- `ApiError` passa a ser criado com os três textos.
- Categorias: `name` e `about` dos cartões e o texto das telas de aviso viram triplas;
  a API devolve só o do idioma atual. Nomes de serviços (Facebook, TikTok) não mudam,
  só os que são frases.
- Bandeja do Windows: triplas.
- IA: o pedido à OpenAI diz o idioma do motivo.
- Migração 12: se já existe usuário e não há `language`, grava `"pt"`.
- `GET /api/auth/status` passa a devolver `language` (ou `null` se não há).
  `PUT /api/language` grava o idioma: com login, sempre; sem login, só enquanto o
  primeiro acesso não foi criado (mesmo nível de confiança da tela de criar acesso).
- Sem idioma salvo (instalação nova antes do primeiro acesso), o servidor usa inglês.

### Painel (React)

- `web/src/i18n.ts`: `t(pt, en, es)`, idioma atual global vindo do servidor, e os
  formatadores de data/número por idioma (substitui o `'pt-BR'` fixo em `format.ts`,
  `charts.tsx`, `Dashboard.tsx`, `Settings.tsx`).
- Ao trocar o idioma, o painel recarrega os dados para pegar os textos do servidor no
  idioma novo.
- `<html lang>` acompanha o idioma.
- Cada texto de cada página vira `t(...)`.

### README

- `README.md` em inglês, `README.pt-BR.md` em português, link no topo de cada um.

## Testes

- Servidor: idioma padrão pt em instalação existente (migração), en sem idioma e sem
  usuário; `PUT /api/language` recusado sem login depois do primeiro acesso; erro da API
  e cartões de Categorias no idioma escolhido; log com "Código / Code".
- Painel: build sem erro; conferência no navegador das três línguas nas telas principais.

## Deixado para quem implementa

- Redação exata das traduções em inglês e espanhol (seguindo o estilo acima).
- Ordem das telas na conversão.
