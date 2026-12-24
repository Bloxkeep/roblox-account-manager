// Bloxkeep's Discord bot, in Rust: written after the JavaScript bot it replaced, module for module. Its checks: cargo test
// here, and the suites in services/DiscordBot/test (a fake Discord, wrangler dev).
#![allow(dead_code)]
mod asks;
mod calls;
mod captcha;
mod discord;
mod errors;
mod entry;
mod feeds;
pub mod gateway;
mod ideas;
mod itempics;
mod emojis;
mod js;
mod online;
mod prices;
mod remote;
mod setup;
mod sources;
mod statpicks;
mod setups;
mod wiki;
mod texts;
#[cfg(test)]
mod same_as_js;
