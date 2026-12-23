// Bloxkeep's Discord bot, in Rust: the same bot as the JavaScript one it replaces (services/DiscordBot/worker), module
// for module.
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
