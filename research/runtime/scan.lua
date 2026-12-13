local prefix = ...
return function(bytes)
    local pos, sum = 1, 0
    while true do
        local first, last = string.find(bytes, prefix, pos, true)
        if not first then return sum end
        sum = sum + first
        pos = last + 1
    end
end
