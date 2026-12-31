//! The list of the migrations in the directory `migrations/`.

use super::{Migration, data};

/// A migration whose statements are in the file with its version.
macro_rules! migration {
    ($version:literal $(, $data:expr)?) => {
        Migration {
            version: $version,
            mariadb: include_str!(concat!("../../migrations/Version", $version, ".sql")),
            mysql: None,
            data: migration!(@data $($data)?),
        }
    };
    (@data) => { None };
    (@data $data:expr) => { Some($data) };
}

/// A migration with other statements for MySQL, which has a type for JSON.
macro_rules! json_migration {
    ($version:literal $(, $data:expr)?) => {
        Migration {
            mysql: Some(include_str!(concat!("../../migrations/mysql/Version", $version, ".sql"))),
            ..migration!($version $(, $data)?)
        }
    };
}

/// All migrations, the oldest first.
pub(super) const MIGRATIONS: [Migration; 83] = [
    migration!("20180701120000"),
    migration!("20180715160326"),
    migration!("20180730044139"),
    migration!("20180805183527"),
    migration!("20180903202256"),
    migration!("20180905190737"),
    migration!("20180924111853"),
    migration!("20181031220003"),
    migration!("20190124004014"),
    migration!("20190201150324"),
    migration!("20190219200020"),
    migration!("20190305152308"),
    migration!("20190321181243"),
    migration!("20190502161758"),
    migration!("20190510205245"),
    migration!("20190605171157"),
    migration!("20190617100845"),
    migration!("20190706224211"),
    migration!("20190706224219"),
    migration!("20190729162655"),
    migration!("20190730123324"),
    migration!("20190813162649"),
    migration!("20191024100951"),
    migration!("20191108151534"),
    migration!("20191113132640"),
    migration!("20191116110124"),
    migration!("20191204120823"),
    migration!("20200109102138"),
    migration!("20200125123942"),
    migration!("20200204124425"),
    migration!("20200205115243"),
    migration!("20200205115244", data::move_rates),
    migration!("20200308171950"),
    migration!("20200323163038"),
    migration!("20200323163039"),
    migration!("20200413133226"),
    migration!("20200524142042"),
    migration!("20200705152310"),
    migration!("20200725213424"),
    migration!("20210316224358"),
    migration!("20210320162820"),
    migration!("20210405105611"),
    migration!("20210605154245"),
    migration!("20210704111542"),
    migration!("20210717211144"),
    migration!("20210719123928"),
    migration!("20210727104955"),
    migration!("20210802152259"),
    migration!("20210802152814", data::set_dates),
    migration!("20210802160837"),
    migration!("20210802174318"),
    migration!("20210802174319", data::mark_teamleads),
    migration!("20210802174320"),
    migration!("20211008092010"),
    migration!("20211230163612"),
    migration!("20220101204501"),
    migration!("20220315224645"),
    migration!("20220404150236"),
    migration!("20220531145920"),
    migration!("20220722125847"),
    migration!("20230126002049"),
    migration!("20230126002050"),
    migration!("20230327143628"),
    migration!("20230606125948"),
    migration!("20230819090536"),
    migration!("20231130000719"),
    migration!("20240214061246"),
    migration!("20240326125247"),
    migration!("20240920105524", data::add_contract_types),
    migration!("20240926111739"),
    json_migration!("20250608143244"),
    migration!("20251031142000"),
    migration!("20251031143000"),
    migration!("20251214160001"),
    migration!("20260530080724"),
    migration!("20260802144517"),
    migration!("20260802173206"),
    migration!("20260802183206", data::set_customer_language),
    migration!("20260804090000"),
    migration!("20260917080000", data::replace_languages),
    json_migration!("20261025120000", data::convert_roles),
    migration!("20261122120000"),
    migration!("20261221120000"),
];
