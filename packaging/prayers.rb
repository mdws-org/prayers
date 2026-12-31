# Draft for mdws-org/homebrew-tap Formula/prayers.rb. Not published: the url
# and sha256 are filled in when a tagged release of the repository exists.
class Prayers < Formula
  desc "Orthodox prayer book of orthodoxprayers.net, typeset in the terminal"
  homepage "https://orthodoxprayers.net"
  url "https://github.com/mdws-org/prayers/archive/refs/tags/v0.1.0.tar.gz"
  sha256 "REPLACE_WITH_RELEASE_TARBALL_SHA256"
  license all_of: ["MIT", "OFL-1.1"]

  depends_on "rust" => :build

  def install
    system "cargo", "install", *std_cargo_args
  end

  test do
    assert_match "Morning Rule", shell_output("#{bin}/prayers list")
    assert_match "KATHISMA", shell_output("#{bin}/prayers kathisma 1 --text").upcase
  end
end
