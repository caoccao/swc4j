/*
 * Copyright (c) 2026-2027. caoccao.com Sam Cao
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

package com.caoccao.swc4j.compiler.jdk17.ast.utils;

import java.lang.invoke.MethodType;
import java.lang.reflect.InvocationHandler;
import java.lang.reflect.Method;
import java.util.Arrays;
import java.util.List;

/**
 * Passes the calls of an interface to an object whose class does not implement it.
 * <p>
 * The compiler generates a class for each interface that a program converts objects to. Only the runtime knows the objects
 * that a method gets by an adapter, so it needs an adapter for them that does not depend on a generated class.
 *
 * @param object the object or the function
 */
record InterfaceInvocationHandler(Object object) implements InvocationHandler {
    @Override
    public Object invoke(Object proxy, Method method, Object[] arguments) throws Throwable {
        Object[] args = arguments == null ? new Object[0] : arguments;
        if (method.getDeclaringClass() == AdaptedValue.class) {
            return object;
        }
        if (method.getDeclaringClass() == FunctionValue.class) {
            return FunctionApiUtils.getIdentity(object);
        }
        if (method.getDeclaringClass() == Object.class) {
            return switch (method.getName()) {
                case "equals" -> NumberApiUtils.isEqual(object, args[0]);
                case "hashCode" -> object.hashCode();
                default -> object.toString();
            };
        }
        MemberApiUtils.SourceName sourceName = MemberApiUtils.getSourceName(method);
        boolean isSetter = method.getReturnType() == void.class;
        Object result = null;
        if (sourceName.isMethod()) {
            // Preserve explicit null when the interface parameter permits it.
            Object[] actualArgs = args.clone();
            String descriptor = MethodType.methodType(method.getReturnType(), method.getParameterTypes()).toMethodDescriptorString();
            SourceNames names = method.getDeclaringClass().getDeclaredAnnotation(SourceNames.class);
            var nullable = names == null ? List.of() : Arrays.asList(names.nullableParameters());
            for (int i = 0; i < args.length; i++) {
                if (args[i] == null && !nullable.contains(method.getName() + ";" + descriptor + ";" + i)) {
                    actualArgs[i] = FunctionApiUtils.OMITTED;
                }
            }
            result = FunctionApiUtils.callMember(object, sourceName.name(), actualArgs, descriptor);
        } else {
            Object key = sourceName.isIndex() ? args[0] : sourceName.name();
            if (isSetter) {
                ObjectApiUtils.setMember(object, key, args[args.length - 1]);
            } else {
                result = ObjectApiUtils.getMember(object, key);
            }
        }
        return isSetter ? null : MemberApiUtils.convert(result, method.getReturnType());
    }
}
