set windows-shell := ["powershell.exe", "-NoLogo", "-NoProfile", "-Command"]

# Generate mappings and stylesheets.
run:
    cargo run -- data
    cargo run -- discord
    cargo run -- generate

# Print Unicode entries missing from the Discord-supported mapping.
debug:
    cargo run -- debug
