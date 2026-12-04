//! 应用编排层：只组装本地 trait 与命令/事件，不引入外部服务。

pub mod anti_censor;
pub mod arrow_nav;
pub mod clicker;
pub mod auto_attack;
pub mod auto_compass;
pub mod capture_tool;
pub mod damage_compare;
pub mod local_rule_engine;
pub mod loot_filter;
pub mod lua_callbacks;
pub mod macro_engine;
pub mod magic_box;
pub mod mcp_server;
pub mod paragon;
pub mod recent_inventory_item;
pub mod smart_pickup;
pub mod tts_stream;
pub mod workflow_application;
pub mod world_events_application;
pub mod world_map_application;
pub mod worm_tour;
