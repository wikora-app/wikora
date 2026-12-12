# Segurança

## Como relatar uma vulnerabilidade

**Não abra uma issue pública.** Use o relato privado de vulnerabilidades do GitHub (aba *Security* → *Report a vulnerability*) deste repositório.

Inclua, se possível: versão ou commit, passos para reproduzir, impacto esperado e sugestão de correção.

## O que esperar

- Confirmação de recebimento assim que possível.
- Avaliação e correção priorizadas pela gravidade.
- Crédito no aviso de segurança, se você quiser.

## Princípios de segurança do projeto

- Chaves de API são exibidas uma única vez e guardadas apenas como hash.
- Agentes só acessam as pastas e ferramentas liberadas para eles.
- Toda requisição de agente, aceita ou negada, vai para o log de auditoria.
- Segredos nunca entram no repositório nem nos cofres.
