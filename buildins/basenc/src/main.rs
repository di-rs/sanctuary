use clap::Parser;
use cli_encoding::Format;
use cli_schema::Schema;

#[derive(clap::Args)]
#[group(required = true, multiple = false)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "The upstream CLI selects its encoding with mutually exclusive long flags."
)]
struct Encodings {
    #[arg(long, help = "RFC 4648 Base64")]
    base64: bool,
    #[arg(long, help = "URL-safe Base64")]
    base64url: bool,
    #[arg(long, help = "RFC 4648 Base32")]
    base32: bool,
    #[arg(long, help = "Extended hexadecimal Base32")]
    base32hex: bool,
    #[arg(long, help = "Hexadecimal")]
    base16: bool,
    #[arg(long, help = "Binary, most significant bit first")]
    base2msbf: bool,
    #[arg(long, help = "Binary, least significant bit first")]
    base2lsbf: bool,
    #[arg(long, help = "Bitcoin Base58")]
    base58: bool,
    #[arg(long, help = "ZeroMQ Z85")]
    z85: bool,
}

impl Encodings {
    const fn format(&self) -> Format {
        if self.base64 {
            Format::Base64
        } else if self.base64url {
            Format::Base64Url
        } else if self.base32 {
            Format::Base32
        } else if self.base32hex {
            Format::Base32Hex
        } else if self.base16 {
            Format::Base16
        } else if self.base2msbf {
            Format::Base2Msbf
        } else if self.base2lsbf {
            Format::Base2Lsbf
        } else if self.base58 {
            Format::Base58
        } else {
            Format::Z85
        }
    }
}

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[command(flatten)]
    encodings: Encodings,
    #[command(flatten)]
    options: cli_encoding::Options,
}

fn main() -> std::process::ExitCode {
    Args::run(|| {
        let args = Args::parse();
        cli_encoding::run(args.encodings.format(), &args.options, "basenc")
    })
}
