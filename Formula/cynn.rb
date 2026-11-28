class Cynn < Formula
  desc "Codebase archaeology CLI & agent forensic primitive. Don't just blame it, trace its cynn."
  homepage "https://nayansrivastav.github.io/cynn/"
  version "0.2.4"
  license "MIT"

  on_macos do
    if Hardware::CPU.arm?
      url "https://github.com/NayanSrivastav/cynn/releases/download/v0.2.4/cynn-v0.2.4-aarch64-apple-darwin.tar.gz"
      sha256 "597dc10f27ba34234c478c4ae5734ac524056515cde9750f8fc8a7df355b68b6"

      def install
        bin.install "git-cynn" if File.exist?("git-cynn")
        bin.install "cynn" if File.exist?("cynn")
        bin.install_symlink bin/"cynn" => "git-cynn" unless File.exist?(bin/"git-cynn")
      end
    else
      url "https://github.com/NayanSrivastav/cynn/archive/refs/tags/v0.2.4.tar.gz"
      sha256 "e0ebd2441e2342723cba98dc3411ac7971f213984d24b725fbd49ddd1799343c"
      depends_on "rust" => :build

      def install
        system "cargo", "install", *std_cargo_args
      end
    end
  end

  on_linux do
    url "https://github.com/NayanSrivastav/cynn/archive/refs/tags/v0.2.4.tar.gz"
    sha256 "e0ebd2441e2342723cba98dc3411ac7971f213984d24b725fbd49ddd1799343c"
    depends_on "rust" => :build

    def install
      system "cargo", "install", *std_cargo_args
    end
  end

  test do
    system "#{bin}/cynn", "--version"
    system "#{bin}/git-cynn", "--version"
  end
end
