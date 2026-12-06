# Architecture

Status: draft
Owner: the owner
Date: YYYY-MM-DD

This page describes how the project is built: its parts, their layers, the data flow and the contracts other code relies on. Rules for code live in [standards](../standards/README.md); decisions live in [ADRs](../decisions/README.md). Keep section numbers stable once another page links them.

## 1. A call, end to end

<One request or job followed from input to output, naming each part it passes.>

## 2. Principles

<The few design rules this project holds above the standards, each with its reason.>

## 3. System diagram

<A Mermaid diagram of the parts and the data that flows between them (WR-07).>

## 4. Parts and layers

<One row per package, crate, module or service. `harness/architecture.toml` is the source of the layer each part sits in; [ARCHITECTURE.md](../../ARCHITECTURE.md) shows the same table at the root. Dependencies point down the layers (CODE-12).>

| Layer | Holds | Parts |
| --- | --- | --- |

## 5. Core data model

<The main types and what each one means.>

## 6. Ports

<The interfaces the core needs from the outside world, and which adapter implements each.>

## 7. Contracts

<Each public surface (CLI, output format, file format, wire protocol) with its snapshot and version rule (COMPAT-01).>

## 8. Errors

<How errors are typed, which codes exist and what a person or agent sees (CODE-18).>

## 9. Config

<Config files, their locations and layering.>

## 10. Security

<Trust boundaries; each one has an entry in [THREATS.md](../../THREATS.md) (SEC-01).>

## 11. Decisions that need an ADR

<One row per open decision that the architecture rests on. An ADR takes its number when it is written, by the rule in [decisions/README.md](../decisions/README.md#numbering).>

| Decision | Section | ADR |
| --- | --- | --- |

## 12. Risks and unverified assumptions

<Each risk with the spike that settles it (IDs in [open-spikes.md](../research/open-spikes.md)).>
