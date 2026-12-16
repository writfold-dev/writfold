# Offline test double only. JSON::PP and Digest::SHA ship in the tools image.
use strict;
use warnings;
use JSON::PP qw(encode_json decode_json);
use Digest::SHA qw(sha256_hex);

my ($pkg, $rev, $capture, $fault) = @ARGV;
local $/;
sub git {
    open my $fh, '-|', 'git', @_ or die $!;
    my $data = <$fh> // '';
    close $fh or die "git failed: $?";
    return $data;
}
sub load {
    open my $fh, '<:raw', "$pkg/$_[0]" or die $!;
    return scalar <$fh>;
}
sub save {
    open my $fh, '>:raw', $_[0] or die $!;
    print $fh $_[1] or die $!;
    close $fh or die $!;
}
my $commit = git('rev-parse', $fault eq 'old' ? "$rev^" : $rev);
$commit =~ s/\n\z//;
sub observe {
    my ($call) = @_;
    my $path = $call->{path};
    my %base = (id => $call->{id}, path => $path, commit => $commit);
    my $entry = git('ls-tree', $commit, '--', $path);
    return {%base, error => 'absent'} unless length $entry;
    my ($mode, undef, $blob) = split /\s+/, $entry;
    my $bytes = git('cat-file', 'blob', $blob);
    my $text = '';
    open my $file, '<:raw', \$bytes or die $!;
    local $/ = "\n";
    $text .= scalar(<$file>) // '' for 1 .. $call->{lines};
    my ($end, $size) = (length $text, length $bytes);
    return {%base, mode => $mode, blob => $blob, length => $size,
            sha256 => sha256_hex($bytes), text => $text, range => [0, $end],
            omitted => $end < $size ? [$end, $size] : undef};
}
my $calls = decode_json(scalar <STDIN>);
my @results = map { observe($_) } @$calls;
save($capture, encode_json(\@results)) unless $fault eq 'no-capture';
my @replies = map {
    +{role => 'tool', id => $_->{id}, content => $_->{text},
      status => $_->{error} // ($_->{omitted} ? 'line limit' : 'complete')}
} @results;
my $request = {invocation => decode_json(load('invocation.json'))->{id}, messages => [
    {role => 'system', content => load('instructions.md')},
    {role => 'user', content => load('input')},
    {role => 'assistant', calls => $calls}, @replies,
]};
my $wire = encode_json($request) . "\n";
save("$capture.log", $wire);
# Damage only the encoded request, leaving both the capture and log intact.
if    ($fault eq 'digit')       { $wire =~ s/fallback=50/fallback=5/ }
elsif ($fault eq 'swap')        { $wire =~ s/fallback=5([01])/'fallback=5'.(1-$1)/ge }
elsif ($fault eq 'marker')      { $wire =~ s/"line limit"/"complete"/ }
elsif ($fault eq 'role')        { $wire =~ s/"role":"tool"/"role":"user"/ }
elsif ($fault eq 'instruction') { $wire =~ s/Do not edit files\.// }
elsif ($fault eq 'duplicate')   { $wire =~ s/"role":"tool"/"role":"user","role":"tool"/ }
elsif ($fault eq 'extra')       { $wire =~ s/"role":"tool"/"role":"tool","private":1/ }
elsif ($fault eq 'frames')      { $wire .= $wire }
elsif ($fault eq 'no-wire')     { $wire = '' }
elsif ($fault eq 'leak')        { $wire =~ s/"role":"tool"/"role":"tool","secret":"SYNTHETIC_PRIVATE"/ }
elsif ($fault !~ /^(clean|old|no-capture)$/) { die 'unknown case' }
print $wire or die $!;
