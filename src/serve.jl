# Solves systems for Numogram. A question: "n t0 t1", parameters, beginnings, a function; each on a line of its own.
# The answer: "<<RUN>> steps" and the times, states and their rates as Float64; or "<<BAD>> why".
using OrdinaryDiffEqRosenbrock
const Sci = OrdinaryDiffEqRosenbrock.SciMLBase
const nan = NaN
# Outside of its domain a function has no value here, and is no error.
within(ok, f, x) = ok ? f(x) : oftype(float(x), NaN)
q_neg(x) = -x
q_percent(x) = x / 100
q_less(a, b) = a * (1 - b)
q_more(a, b) = a * (1 + b)
q_square(x) = x * x
q_sqrt(x) = within(x >= 0, sqrt, x)
q_ln(x) = within(x >= 0, log, x)
q_log10(x) = within(x >= 0, log10, x)
q_log2(x) = within(x >= 0, log2, x)
q_asin(x) = within(abs(x) <= 1, asin, x)
q_acos(x) = within(abs(x) <= 1, acos, x)
q_acosh(x) = within(x >= 1, acosh, x)
q_atanh(x) = within(abs(x) <= 1, atanh, x)
q_sin(x) = within(isfinite(x), sin, x)
q_cos(x) = within(isfinite(x), cos, x)
q_tan(x) = within(isfinite(x), tan, x)
q_cot(x) = 1 / q_tan(x)
q_sec(x) = 1 / q_cos(x)
q_csc(x) = 1 / q_sin(x)
for f in (:cbrt, :abs, :atan, :sinh, :cosh, :tanh, :asinh, :exp, :floor, :ceil, :trunc) @eval $(Symbol(:q_, f))(x) = $f(x) end
q_round(x) = sign(x) * floor(abs(x) + 0.5)
q_places(v, d) = (k = exp10(d); q_round(v * k) / k)
q_frac(x) = x - trunc(x)
q_sign(x) = sign(x)
q_step(x) = isnan(x) ? x : x >= 0 ? one(x) : zero(x)
q_pow(a, b) = a < 0 && b != round(b) ? oftype(float(a * b), NaN) : a < 0 ? (iseven(round(b)) ? 1 : -1) * (-a)^b : a^b
q_root(k, v) = v < 0 && k == round(k) && isodd(round(Int, k)) ? -(-v)^(1 / k) : q_pow(v, 1 / k)
q_logbase(b, v) = q_ln(v) / q_ln(b)
q_min(a, b) = isnan(a) || isnan(b) ? a + b : min(a, b)
q_max(a, b) = isnan(a) || isnan(b) ? a + b : max(a, b)
q_mod(a, b) = a - b * floor(a / b)
q_atan2(a, b) = atan(a, b)
# The same formulas as in plot.rs
const lanczos = [676.5203681218851, -1259.1392167224028, 771.3234287776531, -176.6150291621406, 12.507343278686905, -0.13857109526572012, 9.984369578019572e-6, 1.5056327351493116e-7]
function q_gamma(x)
    x <= 0 && x == round(x) && return oftype(float(x), NaN)
    x < 0.5 && return pi / (sin(pi * x) * q_gamma(1 - x))
    x > 171.7 && return oftype(float(x), Inf)
    x -= 1
    t = x + 7.5
    s = 0.9999999999998099 + sum(c / (x + i) for (i, c) in enumerate(lanczos))
    p = t^((x + 0.5) / 2)
    sqrt(2pi) * p * exp(-t) * p * s
end
q_factorial(x) = q_gamma(x + 1)
function q_erf(x)
    a = abs(x)
    a > 6 && return sign(x)
    if a < 2.5
        term, total, k = x, x, 0
        while abs(term) > 1e-17 * abs(total); k += 1; term *= -x * x / k; total += term / (2k + 1) end
        return total * 2 / sqrt(pi)
    end
    c = a
    for k in 60:-1:1; c = a + k / 2 / c end
    sign(x) * (1 - exp(-a * a) / sqrt(pi) / c)
end

const known = Dict{String,Function}()
numbers(s) = parse.(Float64, split(s))
function course(f, start, span, p)
    problem = Sci.ODEProblem{true}(f, start, span, p)
    # Long steps are right at their ends, less so between them.
    go(rel, tiny, longest) = Sci.solve(problem, Rodas5P(); reltol = rel, abstol = tiny, maxiters = 200_000, dtmax = longest)
    # Once roughly: how large each state gets says what is small for it.
    rough = go(1e-4, fill(1e-12, length(start)), span[2] - span[1])
    large = [maximum(u -> isfinite(u[i]) ? abs(u[i]) : 0.0, rough.u) for i in eachindex(start)]
    s = go(1e-7, 1e-7 .* large .+ 1e-30, (span[2] - span[1]) / 300)
    s.retcode == Sci.ReturnCode.MaxIters && return "Julia needs too many steps for this as well"
    # Points between the steps: they come from the solver, which knows the curve better than its ends do.
    t = length(s.t) > 20_000 ? s.t : sort!(unique!([s.t; [a + (b - a) * k / 4 for (a, b) in zip(s.t, s.t[2:end]) for k in 1:3]]))
    x, r = s.(t), s.(t, Val{1})
    good = something(findfirst(i -> !(all(isfinite, x[i]) && all(isfinite, r[i])), eachindex(t)), length(t) + 1) - 1
    good < 2 && return "Julia finds no way on from the beginning: a rate may be infinite there"
    (t[1:good], x[1:good], r[1:good])
end
answer(s::String) = println(stdout, "<<BAD>> ", s)
function answer((t, x, r))
    println(stdout, "<<RUN>> ", length(t))
    # At once: each write is a way to the system and back.
    write(stdout, vcat(t, x..., r...))
end
println("<<READY>>"); flush(stdout)
while !eof(stdin)
    head, p, start, code = numbers(readline()), numbers(readline()), numbers(readline()), readline()
    try
        f = get!(() -> Core.eval(Main, Meta.parse(code)), known, code)
        answer(Base.invokelatest(course, f, start, (head[1], head[2]), p))
    catch e
        answer("Julia failed at this: " * first(split(sprint(showerror, e), '\n')))
    end
    flush(stdout)
end
